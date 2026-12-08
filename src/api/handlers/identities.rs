//! 身份管理 handlers

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use uuid::Uuid;

use super::helpers::{
    require_admin, require_auth, require_super_admin, require_tenant_admin_scope, ApiState,
};
use crate::api::error::ApiError;
use crate::api::jwt::AgentContext;
use crate::services::LicenseService;

pub async fn list_identities_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Query(query): Query<crate::api::models::ListIdentitiesQuery>,
) -> Result<impl IntoResponse, ApiError> {
    require_super_admin(&state, &agent_context).await?;
    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);
    let identities = match query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        // 有搜索词时走带过滤的分页查询（姓名 / 用户名 / 邮箱）
        Some(keyword) => crate::db::repositories::identity::IdentityRepository::new(
            state.agent_repo.pool().clone(),
        )
        .list_filtered(limit, offset, query.tenant_id, keyword)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?,
        None => match query.tenant_id {
            Some(tenant_id) => state
                .identity
                .list_by_tenant(tenant_id, limit, offset, None)
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?,
            None => state
                .identity
                .list(limit, offset, None)
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?,
        },
    };
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "data": identities })),
    ))
}

pub async fn create_identity_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::CreateIdentityBody>,
) -> Result<impl IntoResponse, ApiError> {
    let requester_id = require_admin(&state, &agent_context).await?;
    let is_super = state
        .permission
        .is_super_admin(requester_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if !is_super && body.identity_type != "user" {
        return Err(ApiError::Forbidden(
            "Tenant admins can only create user identities".to_string(),
        ));
    }

    if body.is_system_admin {
        tracing::warn!(
            "Ignoring deprecated is_system_admin on identity create; use system_role_assignments"
        );
    }

    let is_user = body.identity_type == "user";
    let requested_tenant = body.tenant_id;
    let default_tenant = state
        .tenant
        .get_default()
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    let bind_tenant = requested_tenant.or_else(|| default_tenant.map(|t| t.id));
    if is_user && bind_tenant.is_none() {
        return Err(ApiError::BadRequest(
            "A tenant is required for user identities. Set a default tenant or provide tenant_id."
                .to_string(),
        ));
    }
    if !is_super {
        if let Some(tenant_id) = bind_tenant {
            require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
        }
    }

    let new_identity: crate::models::identity::NewIdentity = body.into();

    // 检查 License 用户配额（仅当配置了 License 文件时生效，且仅统计 user 类型）
    if new_identity.identity_type == crate::models::identity::IdentityType::User {
        let license = LicenseService::new();
        if license.is_configured() {
            let current = state
                .identity
                .count_users()
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?;
            license.can_create_user(current)?;
        }
    }

    let identity = state
        .identity
        .create(new_identity)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    if is_user {
        if let Some(tenant_id) = bind_tenant {
            state
                .tenant_role_assignment
                .assign(identity.id, tenant_id, "member", Some(requester_id))
                .await
                .map_err(|e| {
                    ApiError::BadRequest(format!("Failed to bind user to tenant: {}", e))
                })?;
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(identity).unwrap()),
    ))
}

pub async fn get_identity_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_super_admin(&state, &agent_context).await?;
    let identity = state
        .identity
        .get(id)
        .await
        .map_err(|e| ApiError::NotFound(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound("Identity not found".to_string()))?;
    Ok((
        StatusCode::OK,
        Json(serde_json::to_value(identity).unwrap()),
    ))
}

pub async fn update_identity_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(id): Path<Uuid>,
    Json(body): Json<crate::api::models::UpdateIdentityBody>,
) -> Result<impl IntoResponse, ApiError> {
    require_super_admin(&state, &agent_context).await?;
    if body.is_system_admin.is_some() {
        tracing::warn!(
            identity_id = %id,
            "Ignoring deprecated is_system_admin on identity update; use system_role_assignments"
        );
    }
    let identity = state
        .identity
        .update(id, body.into())
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((
        StatusCode::OK,
        Json(serde_json::to_value(identity).unwrap()),
    ))
}

pub async fn delete_identity_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_super_admin(&state, &agent_context).await?;
    state
        .identity
        .delete(id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::json!({"deleted": id}))))
}

/// Search identities by name/email/username
/// GET /identities/search?q={query}&limit={limit}
pub async fn search_identities_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Query(query): Query<SearchIdentitiesQuery>,
) -> Result<impl IntoResponse, ApiError> {
    // Require authentication - any logged in user can search, but results are
    // scoped to the caller's tenants to avoid cross-tenant user disclosure.
    let identity_id = require_auth(&agent_context)
        .await
        .map_err(|e| ApiError::Unauthorized(e.to_string()))?;

    let query_str = query.q.trim();
    if query_str.is_empty() {
        return Err(ApiError::BadRequest(
            "Query parameter 'q' is required".to_string(),
        ));
    }

    let limit = query.limit.unwrap_or(10).min(50);

    let perm_ctx = state
        .permission
        .build_context(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    let is_super = perm_ctx
        .system_roles
        .iter()
        .any(|r| r == "super_admin" || r == "marketplace_admin");

    let identities = if is_super {
        // 系统管理员跨租户可见
        state
            .identity
            .search(query_str, limit)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
    } else {
        let mut tenant_ids: Vec<Uuid> = perm_ctx.tenant_roles.iter().map(|(t, _)| *t).collect();
        tenant_ids.sort_unstable();
        tenant_ids.dedup();
        if tenant_ids.is_empty() {
            Vec::new()
        } else {
            state
                .identity
                .search_in_tenants(query_str, limit, &tenant_ids)
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?
        }
    };

    // Convert to search result format (without sensitive fields)
    let results: Vec<serde_json::Value> = identities
        .into_iter()
        .map(|i| {
            serde_json::json!({
                "id": i.id,
                "name": i.name,
                "username": i.username,
                "display_name": i.display_name,
                "email": i.email,
                "avatar_url": i.avatar_url,
                "identity_type": i.identity_type.to_string(),
            })
        })
        .collect();

    Ok((StatusCode::OK, Json(serde_json::json!({"data": results}))))
}

#[derive(serde::Deserialize)]
pub struct SearchIdentitiesQuery {
    pub q: String,
    #[serde(default)]
    pub limit: Option<i64>,
}
