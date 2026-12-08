//! Tenant-scoped SSO / SCIM configuration handlers.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use uuid::Uuid;

use super::helpers::{require_tenant_admin_scope, ApiState};
use crate::api::error::ApiError;
use crate::api::jwt::AgentContext;

#[derive(Debug, Deserialize)]
pub struct IdpConfigBody {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub config: serde_json::Value,
    /// Write-only; omitted keeps the existing secret.
    pub client_secret: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScimEnabledBody {
    pub enabled: bool,
}

pub async fn list_idp_configs_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(tenant_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    let configs = state
        .idp
        .list_public(tenant_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::json!({ "data": configs }))))
}

pub async fn save_idp_config_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path((tenant_id, provider)): Path<(Uuid, String)>,
    Json(body): Json<IdpConfigBody>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    let config = state
        .idp
        .save(
            tenant_id,
            &provider,
            body.enabled,
            body.config,
            body.client_secret.as_deref(),
        )
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    // 同一租户只能启用一个身份源：启用当前 provider 后，把同租户其他 provider 关掉。
    // 配置本身保留，切换回来时不用重填。
    if body.enabled {
        let pool = state.agent_repo.pool().clone();
        sqlx::query(
            "UPDATE tenant_idp_configs SET enabled = false, updated_at = NOW() \
             WHERE tenant_id = $1 AND provider <> $2",
        )
        .bind(tenant_id)
        .bind(&provider)
        .execute(&pool)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    }

    Ok((StatusCode::OK, Json(config)))
}

pub async fn delete_idp_config_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path((tenant_id, provider)): Path<(Uuid, String)>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    state
        .idp
        .delete(tenant_id, &provider)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::json!({"deleted": true}))))
}

pub async fn get_scim_config_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(tenant_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    let data = state
        .idp
        .scim_public(tenant_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok((StatusCode::OK, Json(data)))
}

pub async fn update_scim_config_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(tenant_id): Path<Uuid>,
    Json(body): Json<ScimEnabledBody>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    let data = state
        .idp
        .set_scim_enabled(tenant_id, body.enabled)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((StatusCode::OK, Json(data)))
}

pub async fn rotate_scim_token_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(tenant_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_tenant_admin_scope(&state, &agent_context, tenant_id).await?;
    let token = state
        .idp
        .rotate_scim_token(tenant_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "token": token,
            "message": "Copy this token now; it will not be shown again."
        })),
    ))
}
