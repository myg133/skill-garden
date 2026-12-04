//! 租户角色分配 handlers

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::helpers::{require_super_admin, require_tenant_admin_scope, ApiState};
use crate::api::error::ApiError;
use crate::api::jwt::AgentContext;

// Tenant role assignment handlers (tenant_admin assigns org owner/admin)

pub async fn assign_tenant_role_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::AssignTenantRoleBody>,
) -> Result<impl IntoResponse, ApiError> {
    let admin_id = require_tenant_admin_scope(&state, &agent_context, body.tenant_id).await?;
    if !matches!(body.role_name.as_str(), "tenant_admin") {
        return Err(ApiError::BadRequest(
            "Only tenant_admin role can be assigned at tenant level".to_string(),
        ));
    }
    let assignment = state
        .tenant_role_assignment
        .assign(
            body.identity_id,
            body.tenant_id,
            &body.role_name,
            Some(admin_id),
        )
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(assignment).unwrap()),
    ))
}

pub async fn revoke_tenant_role_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::RevokeTenantRoleBody>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, body.tenant_id).await?;
    state
        .tenant_role_assignment
        .revoke(body.identity_id, body.tenant_id, &body.role_name)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::json!({"revoked": true}))))
}

pub async fn list_tenant_role_assignments_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Query(query): Query<crate::api::models::ListTenantRoleAssignmentsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    if let Some(tenant_id) = query.tenant_id {
        require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    } else {
        require_super_admin(&state, &agent_context).await?;
    }
    let assignments = if let Some(tenant_id) = query.tenant_id {
        state
            .tenant_role_assignment
            .list_by_tenant(tenant_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
    } else if let Some(identity_id) = query.identity_id {
        state
            .tenant_role_assignment
            .find_by_identity(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
    } else {
        return Err(ApiError::BadRequest(
            "Must provide tenant_id or identity_id".to_string(),
        ));
    };
    let mut data = Vec::with_capacity(assignments.len());
    for assignment in assignments {
        let mut value = serde_json::to_value(&assignment)
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if let Ok(Some(identity)) = state.identity.get(assignment.identity_id).await {
            value["identity"] = serde_json::to_value(identity)
                .map_err(|e| ApiError::InternalError(e.to_string()))?;
        }
        data.push(value);
    }
    Ok((StatusCode::OK, Json(serde_json::json!({ "data": data }))))
}
