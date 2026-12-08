//! 团队（Team）管理 handlers
//!
//! 团队属租户、与组织解耦（见 058 迁移）：一个项目团队可以包含多个部门的成员。
//! 授权锚点是「团队成员身份 + 团队角色」，不再依赖组织成员身份。

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use uuid::Uuid;

use super::helpers::{require_group_access, require_group_manage, ApiState};
use crate::api::error::ApiError;
use crate::api::jwt::AgentContext;

/// 列出团队。
///
/// - 超级管理员：全部，可用 `tenant_id` 过滤
/// - 租户管理员：其管理的租户下的全部团队
/// - 普通用户：所在租户里「自己参与的团队」+「visibility=tenant 的团队」
pub async fn list_groups_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Query(query): Query<crate::api::models::ListGroupsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    use crate::db::repositories::group::GroupRepository;

    let identity_id = agent_context.require_identity()?;
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    let is_super = state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let tenant_ids: Option<Vec<Uuid>> = if is_super {
        query.tenant_id.map(|t| vec![t])
    } else {
        let mut ids = state
            .permission
            .get_tenant_admin_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        for t in state
            .permission
            .get_user_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
        {
            if !ids.contains(&t) {
                ids.push(t);
            }
        }
        if ids.is_empty() {
            return Ok((
                StatusCode::OK,
                Json(serde_json::json!({ "data": Vec::<serde_json::Value>::new(), "total": 0 })),
            ));
        }
        Some(ids)
    };

    let repo = GroupRepository::new(state.agent_repo.pool().clone());
    let total = repo
        .count_by_tenants(tenant_ids.as_deref(), query.q.as_deref())
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let mut groups = repo
        .list_by_tenants(tenant_ids.as_deref(), query.q.as_deref(), limit, offset)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    if let Some(org_id) = query.organization_id {
        groups.retain(|g| g.organization_id == Some(org_id));
    }

    // 非超管：只看自己参与的团队 + tenant 可见性的团队
    if !is_super {
        let mine: Vec<Uuid> = state
            .group
            .get_identity_groups(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
            .into_iter()
            .map(|g| g.id)
            .collect();
        groups.retain(|g| g.visibility == "tenant" || mine.contains(&g.id));
    }

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "data": groups, "total": total })),
    ))
}

pub async fn create_group_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::CreateGroupBody>,
) -> Result<impl IntoResponse, ApiError> {
    let identity_id = agent_context.require_identity()?;

    // 归属租户：显式传入 > 归属部门所属租户 > 调用者所在租户
    let mut tenant_id = body.tenant_id;
    if tenant_id.is_none() {
        if let Some(org_id) = body.organization_id {
            if let Ok(org) = state.organization.get_org(org_id).await {
                tenant_id = org.tenant_id;
            }
        }
    }
    if tenant_id.is_none() {
        tenant_id = state
            .permission
            .get_user_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
            .into_iter()
            .next();
    }
    // 超级管理员没有租户归属：回落到默认租户，避免「无法推断租户」
    if tenant_id.is_none()
        && state
            .permission
            .is_super_admin(identity_id)
            .await
            .unwrap_or(false)
    {
        tenant_id = state
            .tenant
            .get_default()
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
            .map(|t| t.id);
    }
    if tenant_id.is_none() {
        tenant_id = state
            .tenant
            .list(1, 0)
            .await
            .ok()
            .and_then(|list| list.into_iter().next())
            .map(|t| t.id);
    }
    let tenant_id = tenant_id.ok_or_else(|| {
        ApiError::BadRequest("Cannot determine tenant for this team".to_string())
    })?;

    // 权限：超级管理员放行；否则需是该租户的管理员或成员
    let is_super = state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    let tenant_admin_ids = state
        .permission
        .get_tenant_admin_tenant_ids(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if !is_super && !tenant_admin_ids.contains(&tenant_id) {
        let user_tenants = state
            .permission
            .get_user_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if !user_tenants.contains(&tenant_id) {
            return Err(ApiError::Forbidden(
                "You do not belong to this tenant".to_string(),
            ));
        }
    }

    let permission_overrides = body.permission_overrides.clone();
    let mut new_group: crate::models::group::NewGroup = body.into();
    new_group.tenant_id = tenant_id;

    let group = state
        .group
        .create(new_group)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    // 创建者自动成为团队 owner
    state
        .group
        .add_member(identity_id, group.id, "owner".to_string())
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    if let Some(overrides) = permission_overrides {
        for ov in overrides {
            state
                .group_perm_override_repo
                .upsert_override(
                    crate::models::group_permission_override::NewGroupPermissionOverride {
                        group_id: group.id,
                        role_name: ov.role_name,
                        permission_code: ov.permission_code,
                        granted: ov.granted,
                        created_by: Some(identity_id),
                    },
                )
                .await
                .map_err(|e| ApiError::BadRequest(e.to_string()))?;
        }
    }

    state
        .audit_repo
        .create(crate::db::repositories::audit::NewAuditLog {
            agent_id: Some(agent_context.subject.clone()),
            action: "team_created".to_string(),
            resource_type: "group".to_string(),
            resource_id: Some(group.id.to_string()),
            details: serde_json::json!({
                "team_name": group.name,
                "tenant_id": group.tenant_id,
                "organization_id": group.organization_id,
            }),
        })
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(group).unwrap()),
    ))
}

pub async fn get_group_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_group_access(&state, &agent_context, id).await?;
    let group = state
        .group
        .get(id)
        .await
        .map_err(|e| ApiError::NotFound(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound("Team not found".to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::to_value(group).unwrap())))
}

pub async fn update_group_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(id): Path<Uuid>,
    Json(body): Json<crate::api::models::UpdateGroupBody>,
) -> Result<impl IntoResponse, ApiError> {
    require_group_manage(&state, &agent_context, id).await?;
    let group = state
        .group
        .update(id, body.into())
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::to_value(group).unwrap())))
}

pub async fn delete_group_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_group_manage(&state, &agent_context, id).await?;
    state
        .group
        .delete(id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::json!({"deleted": id}))))
}
