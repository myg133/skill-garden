//! 公共辅助函数、类型别名和权限检查

use std::sync::Arc;

use crate::api::error::ApiError;
use crate::api::http_state::AppRouterState;
use crate::api::jwt::AgentContext;

pub type ApiState = Arc<AppRouterState>;

/// 辅助函数：从 Skill 模型中提取字段并执行权限校验
pub(crate) async fn check_skill_perm(
    state: &ApiState,
    identity_id: Option<uuid::Uuid>,
    skill: &crate::models::Skill,
    action: crate::services::SkillAction,
) -> Result<(), ApiError> {
    let vis_str = skill.visibility.as_str();
    check_skill_perm_raw(
        state,
        identity_id,
        &skill.owner_type,
        skill.owner_id,
        skill.author_identity_id,
        &skill.status,
        vis_str,
        skill.marketplace_status.as_deref(),
        Some(&skill.id),
        action,
    )
    .await
}

/// 辅助函数：使用原始字段值执行权限校验
pub(crate) async fn check_skill_perm_db(
    state: &ApiState,
    identity_id: Option<uuid::Uuid>,
    skill: &crate::db::repositories::skill::Skill,
    action: crate::services::SkillAction,
) -> Result<(), ApiError> {
    check_skill_perm_raw(
        state,
        identity_id,
        &skill.owner_type,
        skill.owner_id,
        skill.author_identity_id,
        &skill.status,
        &skill.visibility,
        skill.marketplace_status.as_deref(),
        Some(&skill.id),
        action,
    )
    .await
}

/// 辅助函数：使用原始字段值执行权限校验
pub(crate) async fn check_skill_perm_raw(
    state: &ApiState,
    identity_id: Option<uuid::Uuid>,
    owner_type: &str,
    owner_id: Option<uuid::Uuid>,
    author_identity_id: Option<uuid::Uuid>,
    skill_status: &str,
    visibility: &str,
    marketplace_status: Option<&str>,
    skill_id: Option<&str>,
    action: crate::services::SkillAction,
) -> Result<(), ApiError> {
    let id_id = identity_id.ok_or_else(|| {
        tracing::warn!(
            "Permission check blocked: no identity_id in token (action={:?}, owner_type={})",
            action,
            owner_type
        );
        ApiError::Forbidden("身份信息缺失，请使用新版 API Key 重新认证".to_string())
    })?;

    let skill_tenant_id = match skill_id {
        Some(id) => match state.skill_repo.get_tenant_id(id).await {
            Ok(tenant_id) => tenant_id,
            Err(e) => {
                tracing::warn!(
                    skill_id = %id,
                    error = %e,
                    "Failed to resolve skill tenant for permission; treating as no tenant"
                );
                None
            }
        },
        None if owner_type == "organization" => match owner_id {
            Some(org_id) => match state.organization.get_org(org_id).await {
                Ok(org) => org.tenant_id,
                Err(_) => None,
            },
            None => None,
        },
        None => None,
    };

    state
        .permission
        .check_skill_permission(
            id_id,
            owner_type,
            owner_id,
            author_identity_id,
            skill_status,
            visibility,
            marketplace_status,
            skill_tenant_id,
            skill_id,
            action,
        )
        .await
        .map_err(|e| ApiError::Forbidden(e))?;
    Ok(())
}

/// 按名称解析最新 Skill 并校验当前身份的可读权限。
pub(crate) async fn require_skill_read_by_name(
    state: &ApiState,
    identity_id: uuid::Uuid,
    skill_name: &str,
) -> Result<crate::db::repositories::skill::Skill, ApiError> {
    let skill = state
        .skill_repo
        .find_latest_by_name(skill_name)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_name)))?;
    if check_skill_perm_db(
        state,
        Some(identity_id),
        &skill,
        crate::services::SkillAction::Read,
    )
    .await
    .is_err()
    {
        return Err(ApiError::NotFound(format!(
            "Skill {} not found",
            skill_name
        )));
    }
    Ok(skill)
}

/// 状态/可见性变更成功后，把最新 Skill 文档同步到搜索索引。
/// 索引失败只告警，不影响已生效的业务状态。
pub(crate) async fn reindex_skill(state: &ApiState, skill_id: &str) {
    match state.registry.get_skill(skill_id).await {
        Ok(skill) => {
            if let Err(e) = state.search.update_skill(&skill) {
                tracing::warn!("Failed to update search index for {}: {}", skill_id, e);
            }
        }
        Err(e) => {
            tracing::warn!(
                "Failed to reload skill {} for search index: {}",
                skill_id,
                e
            );
        }
    }
}

/// 辅助函数：批量解析 nt_roles 中的租户中的租户名称（避免 ）循环查询）
pub(crate) async fn build_tenant_role_infos(
    state: &ApiState,
    tenant_roles: &[(uuid::Uuid, String)],
) -> Vec<crate::api::models::TenantRoleInfo> {
    if tenant_roles.is_empty() {
        return Vec::new();
    }
    let ids: Vec<uuid::Uuid> = tenant_roles.iter().map(|(id, _)| *id).collect();
    let name_map = state
        .tenant
        .get_names_by_ids(&ids)
        .await
        .unwrap_or_default();

    tenant_roles
        .iter()
        .map(
            |(tenant_id, role_name)| crate::api::models::TenantRoleInfo {
                tenant_id: *tenant_id,
                tenant_name: name_map
                    .get(tenant_id)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
                role_name: role_name.clone(),
            },
        )
        .collect()
}

/// 统一的管理员权限检查
pub(crate) async fn require_admin(
    state: &ApiState,
    agent_context: &AgentContext,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let is_admin = state
        .permission
        .is_any_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if is_admin {
        return Ok(identity_id);
    }
    Err(ApiError::Forbidden("Admin access required".to_string()))
}

/// 市场管理员权限检查（super_admin / marketplace_admin / marketplace_reviewer）
pub(crate) async fn require_marketplace_admin(
    state: &ApiState,
    agent_context: &AgentContext,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let has_role = state
        .permission
        .has_any_system_role(
            identity_id,
            &["super_admin", "marketplace_admin", "marketplace_reviewer"],
        )
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if has_role {
        return Ok(identity_id);
    }
    Err(ApiError::Forbidden(
        "Marketplace admin access required".to_string(),
    ))
}

/// 市场管理员权限检查（仅 super_admin / marketplace_admin，不含 marketplace_reviewer）
pub(crate) async fn require_marketplace_admin_only(
    state: &ApiState,
    agent_context: &AgentContext,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let has_role = state
        .permission
        .has_any_system_role(identity_id, &["super_admin", "marketplace_admin"])
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if has_role {
        return Ok(identity_id);
    }
    Err(ApiError::Forbidden(
        "Marketplace admin (full) access required".to_string(),
    ))
}

/// 超级管理员权限检查（仅 DB system_role = super_admin）
pub(crate) async fn require_super_admin(
    state: &ApiState,
    agent_context: &AgentContext,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let is_super = state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if is_super {
        return Ok(identity_id);
    }
    Err(ApiError::Forbidden(
        "Super admin access required".to_string(),
    ))
}

/// 租户管理员 scope 检查：super_admin 全局通过；tenant_admin 仅限其管理的租户
pub(crate) async fn require_tenant_admin_scope(
    state: &ApiState,
    agent_context: &AgentContext,
    tenant_id: uuid::Uuid,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let is_super = state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if is_super {
        return Ok(identity_id);
    }
    let tenant_ids = state
        .permission
        .get_tenant_admin_tenant_ids(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if tenant_ids.contains(&tenant_id) {
        return Ok(identity_id);
    }
    Err(ApiError::Forbidden(
        "Tenant admin access required for this tenant".to_string(),
    ))
}

/// 组织所属租户的 scope 检查：super_admin 通过；否则必须有租户归属且为其实例的 tenant_admin
pub(crate) async fn require_org_tenant_scope(
    state: &ApiState,
    agent_context: &AgentContext,
    tenant_id: Option<uuid::Uuid>,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let is_super = state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if is_super {
        return Ok(identity_id);
    }
    let tenant_id = tenant_id
        .ok_or_else(|| ApiError::Forbidden("Organization is not bound to a tenant".to_string()))?;
    let tenant_ids = state
        .permission
        .get_tenant_admin_tenant_ids(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if tenant_ids.contains(&tenant_id) {
        return Ok(identity_id);
    }
    Err(ApiError::Forbidden(
        "Tenant admin access required for this organization".to_string(),
    ))
}

/// 基本身份验证检查（任何已登录用户）
pub(crate) async fn require_auth(agent_context: &AgentContext) -> Result<uuid::Uuid, ApiError> {
    agent_context.require_identity()
}

/// 验证当前用户是指定组织的成员
pub(crate) async fn require_org_member(
    state: &ApiState,
    agent_context: &AgentContext,
    org_id: uuid::Uuid,
    min_role: Option<crate::models::org_membership::OrgRole>,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let is_super = state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if is_super {
        return Ok(identity_id);
    }
    let tenant_ids = state
        .permission
        .get_tenant_admin_tenant_ids(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if !tenant_ids.is_empty() {
        use crate::db::repositories::organization::OrganizationRepository;
        let pool = state.agent_repo.pool().clone();
        let org_repo = OrganizationRepository::new(pool);
        if let Ok(Some(org)) = org_repo.find_by_id(org_id).await {
            if let Some(tid) = org.tenant_id {
                if tenant_ids.contains(&tid) {
                    return Ok(identity_id);
                }
            }
        }
    }
    let ctx = state
        .permission
        .build_context(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    let role_str = ctx
        .org_roles
        .iter()
        .find(|(id, _)| *id == org_id)
        .map(|(_, role)| role.clone())
        .ok_or_else(|| ApiError::Forbidden("Not a member of this organization".to_string()))?;
    let role = crate::models::org_membership::OrgRole::from(role_str.as_str());
    if let Some(min_role) = min_role {
        if role < min_role {
            return Err(ApiError::Forbidden(format!(
                "Requires at least {} role in this organization",
                min_role
            )));
        }
    }
    Ok(identity_id)
}

/// 通过 slug 或 UUID 解析组织 ID
pub(crate) async fn resolve_org_id(
    pool: &sqlx::PgPool,
    slug_or_id: &str,
) -> Result<(uuid::Uuid, String), ApiError> {
    use crate::db::repositories::organization::OrganizationRepository;
    let org_repo = OrganizationRepository::new(pool.clone());
    if let Ok(Some(org)) = org_repo.find_by_slug(slug_or_id).await {
        let slug = org.slug.unwrap_or_else(|| org.id.to_string());
        return Ok((org.id, slug));
    }
    if let Ok(id) = uuid::Uuid::parse_str(slug_or_id) {
        if let Ok(Some(org)) = org_repo.find_by_id(id).await {
            let slug = org.slug.unwrap_or_else(|| org.id.to_string());
            return Ok((org.id, slug));
        }
    }
    Err(ApiError::NotFound(format!(
        "Organization '{}' not found",
        slug_or_id
    )))
}

/// 从 Skill 的归属推导审计/统计所需的 `(tenant_id, organization_id)`。
///
/// 组织 Skill：organization_id = owner_id，tenant_id = organizations.tenant_id；
/// 个人 Skill（或组织未绑定租户）：均为 None，审计行保持 NULL。
pub(crate) async fn resolve_skill_scope(
    state: &ApiState,
    owner_type: &str,
    owner_id: Option<uuid::Uuid>,
) -> (Option<uuid::Uuid>, Option<uuid::Uuid>) {
    if owner_type != "organization" {
        return (None, None);
    }
    let Some(org_id) = owner_id else {
        return (None, None);
    };
    match state.organization.get_org(org_id).await {
        Ok(org) => (org.tenant_id, Some(org.id)),
        Err(_) => (None, Some(org_id)),
    }
}

/// 状态迁移成功后记录一条历史；写入失败只告警，不影响已经生效的状态。
pub(crate) async fn record_transition(
    state: &ApiState,
    transition: crate::db::repositories::skill::NewStateTransition,
) {
    if let Err(e) = state.skill_repo.record_transition(&transition).await {
        tracing::warn!(
            "Failed to record skill state transition for {} ({}): {}",
            transition.skill_id,
            transition.action,
            e
        );
    }
}

/// Resolve the tenant that owns a newly created skill.
///
/// Organization-owned skills take the organization's tenant. Personal skills
/// use the creator's tenant-admin tenant, then the first tenant of their
/// organizations, then (for super admins) the oldest tenant.
pub(crate) async fn resolve_skill_tenant(
    state: &ApiState,
    identity_id: uuid::Uuid,
    owner_type: &str,
    owner_id: Option<uuid::Uuid>,
) -> Result<uuid::Uuid, ApiError> {
    if owner_type == "organization" {
        let org_id = owner_id
            .ok_or_else(|| ApiError::BadRequest("organization_id is required".to_string()))?;
        let org = state
            .organization
            .get_org(org_id)
            .await
            .map_err(|e| ApiError::BadRequest(e.to_string()))?;
        return org.tenant_id.ok_or_else(|| {
            ApiError::BadRequest("Organization is not bound to a tenant".to_string())
        });
    }

    if let Some(tenant_id) = state
        .permission
        .get_user_tenant_id(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
    {
        return Ok(tenant_id);
    }

    let via_org: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT o.tenant_id FROM org_memberships om JOIN organizations o ON o.id = om.organization_id \
         WHERE om.identity_id = $1 AND o.tenant_id IS NOT NULL ORDER BY om.joined_at ASC LIMIT 1",
    )
    .bind(identity_id)
    .fetch_optional(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if let Some(tenant_id) = via_org {
        return Ok(tenant_id);
    }

    if state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
    {
        let first: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM tenants ORDER BY created_at ASC LIMIT 1")
                .fetch_optional(state.agent_repo.pool())
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if let Some(tenant_id) = first {
            return Ok(tenant_id);
        }
    }

    Err(ApiError::BadRequest(
        "A tenant context is required to create a skill".to_string(),
    ))
}

/// 团队访问控制：团队成员 / 租户管理员 / 超级管理员可见。
///
/// 团队已与组织解耦（见 058 迁移），因此不再用 `require_org_member` 判定；
/// 组织成员身份与团队权限无关。
pub(crate) async fn require_group_access(
    state: &ApiState,
    agent_context: &AgentContext,
    group_id: uuid::Uuid,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;

    if state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
    {
        return Ok(identity_id);
    }

    let group = state
        .group
        .get(group_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Team {} not found", group_id)))?;

    // 租户管理员可管理本租户所有团队
    if let Some(tenant_id) = group.tenant_id {
        let tenant_admin_ids = state
            .permission
            .get_tenant_admin_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if tenant_admin_ids.contains(&tenant_id) {
            return Ok(identity_id);
        }
    }

    // 团队成员
    let members = state
        .group
        .list_members(group_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if members.iter().any(|m| m.identity_id == identity_id) {
        return Ok(identity_id);
    }

    // tenant 可见性的团队：同租户成员可读
    if group.visibility == "tenant" {
        if let Some(tenant_id) = group.tenant_id {
            let tenant_ids = state
                .permission
                .get_tenant_admin_tenant_ids(identity_id)
                .await
                .unwrap_or_default();
            if !tenant_ids.contains(&tenant_id) {
                // 不是该租户管理员时，退化为「是否是同租户成员」判断
                let user_tenant_ids = state
                    .permission
                    .get_user_tenant_ids(identity_id)
                    .await
                    .unwrap_or_default();
                if user_tenant_ids.contains(&tenant_id) {
                    return Ok(identity_id);
                }
            }
        }
    }

    Err(ApiError::Forbidden(
        "You are not a member of this team".to_string(),
    ))
}

/// 团队管理控制：组 owner/admin、租户管理员、超级管理员。
pub(crate) async fn require_group_manage(
    state: &ApiState,
    agent_context: &AgentContext,
    group_id: uuid::Uuid,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;

    if state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
    {
        return Ok(identity_id);
    }

    let group = state
        .group
        .get(group_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Team {} not found", group_id)))?;

    if let Some(tenant_id) = group.tenant_id {
        let tenant_admin_ids = state
            .permission
            .get_tenant_admin_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if tenant_admin_ids.contains(&tenant_id) {
            return Ok(identity_id);
        }
    }

    let members = state
        .group
        .list_members(group_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if members
        .iter()
        .any(|m| m.identity_id == identity_id && matches!(m.role.as_str(), "owner" | "admin"))
    {
        return Ok(identity_id);
    }

    Err(ApiError::Forbidden(format!(
        "Team owner or admin required for team {}",
        group_id
    )))
}

/// 市场操作权限（按技能所属租户判定）。
///
/// 设计意图：租户 owner 在自己租户内拥有最大权限 —— 上架/下架/审核本租户的技能
/// 不需要额外授予系统级 marketplace_admin；跨租户仍只能由系统级角色操作。
///
/// `allow_reviewer=false` 时排除 marketplace_reviewer（用于上架等写操作）。
pub(crate) async fn require_marketplace_admin_for_skill(
    state: &ApiState,
    agent_context: &AgentContext,
    skill_id: &str,
    allow_reviewer: bool,
) -> Result<uuid::Uuid, ApiError> {
    let identity_id = agent_context.require_identity()?;

    let mut roles = vec!["super_admin", "marketplace_admin"];
    if allow_reviewer {
        roles.push("marketplace_reviewer");
    }
    let global = state
        .permission
        .has_any_system_role(identity_id, &roles)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if global {
        return Ok(identity_id);
    }

    // 租户级：该 Skill 所属租户的租户管理员
    let tenant_id: Option<Option<uuid::Uuid>> =
        sqlx::query_scalar("SELECT tenant_id FROM skills WHERE id = $1")
            .bind(skill_id)
            .fetch_optional(state.agent_repo.pool())
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if let Some(Some(tenant_id)) = tenant_id {
        let tenant_admin_ids = state
            .permission
            .get_tenant_admin_tenant_ids(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if tenant_admin_ids.contains(&tenant_id) {
            return Ok(identity_id);
        }
    }

    Err(ApiError::Forbidden(
        "Marketplace admin access required (global admin, or tenant admin of the skill's tenant)"
            .to_string(),
    ))
}
