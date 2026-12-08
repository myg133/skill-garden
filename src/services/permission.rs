use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::db::repositories::group::GroupRepository;
use crate::db::repositories::{
    GroupPermissionOverrideRepository, OrgMembershipRepository, RolePermissionRepository,
    SystemRoleAssignmentRepository, TenantRoleAssignmentRepository,
};
use crate::models::error::AppError;
use crate::models::org_membership::OrgRole;

/// BuildContext 结果缓存条目
#[derive(Clone)]
struct ContextCacheEntry {
    ctx: PermissionContext,
    cached_at: std::time::Instant,
}

#[derive(Debug, Clone)]
pub struct PermissionContext {
    pub identity_id: Uuid,
    pub system_roles: HashSet<String>,
    /// (tenant_id, role_name)
    pub tenant_roles: Vec<(Uuid, String)>,
    /// (org_id, role_name)
    pub org_roles: Vec<(Uuid, String)>,
    /// (group_id, role_name)
    pub group_roles: Vec<(Uuid, String)>,
}

/// 判断给定的租户角色分配是否覆盖某个租户的 tenant_admin 权限。
///
/// - `tenant_id` 为 `None`（例如个人 Skill）时恒为 false；
/// - 只有当存在 `role_name == "tenant_admin"` 且 `tenant_id` 匹配的分配时才为 true。
pub(crate) fn tenant_admin_covers(assignments: &[(Uuid, String)], tenant_id: Option<Uuid>) -> bool {
    let Some(tenant_id) = tenant_id else {
        return false;
    };
    assignments
        .iter()
        .any(|(tid, role)| *tid == tenant_id && role == "tenant_admin")
}

#[derive(Debug, Clone)]
pub struct ResourceScope {
    pub owner_type: Option<String>,
    pub owner_id: Option<Uuid>,
    pub author_identity_id: Option<Uuid>,
    pub tenant_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub group_id: Option<Uuid>,
}

/// Skill 操作类型，用于权限校验
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkillAction {
    Read,
    Update,
    Delete,
    SubmitReview,
    Approve,
    Reject,
    Publish,
    PublishToMarketplace,
}

/// 读取可见性判定所需的调用者快照（一次构建，可批量评估多个 Skill）。
#[derive(Debug, Clone)]
pub struct SkillReadAccess {
    pub identity_id: Uuid,
    pub is_super_admin: bool,
    pub is_market_admin: bool,
    pub org_ids: HashSet<Uuid>,
    pub group_ids: HashSet<Uuid>,
    /// 用户所属组织所属的 tenant
    pub tenant_ids: HashSet<Uuid>,
    /// 用户作为 tenant_admin 管理的 tenant
    pub tenant_admin_ids: HashSet<Uuid>,
}

/// 读取可见性判定所需的 Skill 字段。
#[derive(Debug, Clone, Copy)]
pub struct SkillReadFields<'a> {
    pub id: &'a str,
    pub owner_type: &'a str,
    pub owner_id: Option<Uuid>,
    pub tenant_id: Option<Uuid>,
    pub author_identity_id: Option<Uuid>,
    pub status: &'a str,
    pub visibility: &'a str,
    pub marketplace_status: Option<&'a str>,
}

impl<'a> From<&'a crate::models::Skill> for SkillReadFields<'a> {
    fn from(skill: &'a crate::models::Skill) -> Self {
        Self {
            id: &skill.id,
            owner_type: &skill.owner_type,
            owner_id: skill.owner_id,
            tenant_id: None,
            author_identity_id: skill.author_identity_id,
            status: &skill.status,
            visibility: skill.visibility.as_str(),
            marketplace_status: skill.marketplace_status.as_deref(),
        }
    }

}

impl<'a> From<&'a crate::models::skill::SkillMetadata> for SkillReadFields<'a> {
    fn from(skill: &'a crate::models::skill::SkillMetadata) -> Self {
        Self {
            id: &skill.id,
            owner_type: &skill.owner_type,
            owner_id: skill.owner_id,
            tenant_id: None,
            author_identity_id: skill.author_identity_id,
            status: &skill.status,
            visibility: skill.visibility.as_str(),
            marketplace_status: skill.marketplace_status.as_deref(),
        }
    }
}

/// Skill 读取可见性的纯判定（不做 DB 查询）。
///
/// 规则：
/// - super_admin；
/// - `status=published && visibility=marketplace`；
/// - 个人 Skill 的 owner/author；
/// - 组织 Skill 的组织成员；
/// - 该 Skill 所属租户的 tenant_admin；
/// - `group_visible`：用户与 Skill 关联的 group 有交集；
/// - `tenant_visible`：Skill 所属组织的 tenant 与用户任一组织所属 tenant 相同；
/// - `shared`：已发布（调用者已登录）；
/// - 市场管理员可读已提交市场的 Skill（任意 marketplace_status）。
pub(crate) fn evaluate_skill_read(
    access: &SkillReadAccess,
    skill: &SkillReadFields<'_>,
    skill_group_ids: &[Uuid],
    skill_tenant_id: Option<Uuid>,
) -> bool {
    if access.is_super_admin {
        return true;
    }
    if skill.status == "published" && skill.visibility == "marketplace" {
        return true;
    }
    if skill.owner_type == "user"
        && (skill.owner_id == Some(access.identity_id)
            || skill.author_identity_id == Some(access.identity_id))
    {
        return true;
    }
    if skill.owner_type == "organization" {
        if let Some(org_id) = skill.owner_id {
            if access.org_ids.contains(&org_id) {
                return true;
            }
        }
    }
    if let Some(tenant_id) = skill_tenant_id {
        // Tenant admins have oversight of tenant-shared/org resources, but not
        // personal private skills belonging to individual users.
        if access.tenant_admin_ids.contains(&tenant_id)
            && (skill.visibility != "private" || skill.owner_type == "organization")
        {
            return true;
        }
    }
    if access.is_market_admin && skill.marketplace_status.is_some() {
        return true;
    }

    match skill.visibility {
        "group_visible" => skill_group_ids
            .iter()
            .any(|group_id| access.group_ids.contains(group_id)),
        "tenant_visible" => skill_tenant_id
            .map(|tenant_id| access.tenant_ids.contains(&tenant_id))
            .unwrap_or(false),
        "shared" => skill.status == "published",
        _ => false,
    }
}

#[derive(Clone)]
pub struct PermissionService {
    system_role_repo: SystemRoleAssignmentRepository,
    tenant_role_repo: TenantRoleAssignmentRepository,
    org_membership_repo: OrgMembershipRepository,
    role_permission_repo: RolePermissionRepository,
    group_perm_override_repo: GroupPermissionOverrideRepository,
    group_repo: GroupRepository,
    /// build_context 结果缓存（TTL=5秒），减少高频权限查询的 DB 负载
    context_cache: Arc<Mutex<std::collections::HashMap<Uuid, ContextCacheEntry>>>,
}

impl std::fmt::Debug for PermissionService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PermissionService").finish()
    }
}

impl PermissionService {
    const CONTEXT_CACHE_TTL_S: u64 = 5;

    pub fn new(
        system_role_repo: SystemRoleAssignmentRepository,
        tenant_role_repo: TenantRoleAssignmentRepository,
        org_membership_repo: OrgMembershipRepository,
        role_permission_repo: RolePermissionRepository,
        group_perm_override_repo: GroupPermissionOverrideRepository,
        group_repo: GroupRepository,
    ) -> Self {
        Self {
            system_role_repo,
            tenant_role_repo,
            org_membership_repo,
            role_permission_repo,
            group_perm_override_repo,
            group_repo,
            context_cache: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }

    pub async fn is_super_admin(&self, identity_id: Uuid) -> Result<bool, AppError> {
        self.system_role_repo
            .has_system_role(identity_id, "super_admin")
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    /// 检查身份是否拥有任一指定的系统角色（单表查询，不构建完整 context）
    pub async fn has_any_system_role(
        &self,
        identity_id: Uuid,
        role_names: &[&str],
    ) -> Result<bool, AppError> {
        let assignments = self
            .system_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(assignments
            .iter()
            .any(|a| role_names.contains(&a.role_name.as_str())))
    }

    /// 检查身份是否为任意管理员（super_admin 或任意租户的 tenant_admin）
    pub async fn is_any_admin(&self, identity_id: Uuid) -> Result<bool, AppError> {
        if self.is_super_admin(identity_id).await? {
            return Ok(true);
        }
        let assignments = self
            .tenant_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(assignments.iter().any(|a| a.role_name == "tenant_admin"))
    }

    /// 检查身份是否为指定租户的 tenant_admin
    pub async fn is_tenant_admin_of(
        &self,
        identity_id: Uuid,
        tenant_id: Uuid,
    ) -> Result<bool, AppError> {
        let assignments = self
            .tenant_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        let pairs: Vec<(Uuid, String)> = assignments
            .into_iter()
            .map(|a| (a.tenant_id, a.role_name))
            .collect();
        Ok(tenant_admin_covers(&pairs, Some(tenant_id)))
    }

    /// 检查身份是否拥有任一指定的租户角色
    pub async fn has_any_tenant_role(
        &self,
        identity_id: Uuid,
        role_names: &[&str],
    ) -> Result<bool, AppError> {
        let assignments = self
            .tenant_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(assignments
            .iter()
            .any(|a| role_names.contains(&a.role_name.as_str())))
    }

    /// 检查身份是否为指定组织的管理员
    pub async fn is_org_admin(&self, identity_id: Uuid, org_id: Uuid) -> Result<bool, AppError> {
        let role = self.get_org_role(identity_id, org_id).await?;
        Ok(role.is_some())
    }

    /// 获取身份作为 tenant_admin 管理的所有租户 ID
    pub async fn get_tenant_admin_tenant_ids(
        &self,
        identity_id: Uuid,
    ) -> Result<Vec<Uuid>, AppError> {
        let assignments = self
            .tenant_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(assignments
            .iter()
            .filter(|a| a.role_name == "tenant_admin")
            .map(|a| a.tenant_id)
            .collect())
    }

    /// 检查用户是否是指定组织的成员
    pub async fn is_org_member(&self, identity_id: Uuid, org_id: Uuid) -> Result<bool, AppError> {
        self.org_membership_repo
            .is_member(identity_id, org_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    /// 获取用户所属的所有组织 ID 列表（仅 ID，用于可见性过滤）
    pub async fn get_user_org_ids(&self, identity_id: Uuid) -> Result<Vec<Uuid>, AppError> {
        self.org_membership_repo
            .list_user_organizations(identity_id)
            .await
            .map(|orgs| orgs.into_iter().map(|(id, _)| id).collect())
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    /// 获取用户所属的主要组织 ID（第一个）
    pub async fn get_user_org_id(&self, identity_id: Uuid) -> Result<Option<Uuid>, AppError> {
        let org_ids = self.get_user_org_ids(identity_id).await?;
        Ok(org_ids.into_iter().next())
    }

    /// 获取用户所属的租户 ID（从 tenant_role_assignments 表）
    pub async fn get_user_tenant_id(&self, identity_id: Uuid) -> Result<Option<Uuid>, AppError> {
        // 从 tenant_role_assignments 获取用户所属的租户
        let tenants = self
            .tenant_role_repo
            .list_user_tenants(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(tenants.into_iter().map(|(id, _)| id).next())
    }

    /// 获取用户在组织中的角色
    pub async fn get_org_role(
        &self,
        identity_id: Uuid,
        org_id: Uuid,
    ) -> Result<Option<OrgRole>, AppError> {
        let role_str = self
            .org_membership_repo
            .get_role(identity_id, org_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;
        Ok(role_str.map(|s| OrgRole::from(s.as_str())))
    }

    /// 获取用户所在的所有组织
    pub async fn get_user_orgs(
        &self,
        identity_id: Uuid,
    ) -> Result<Vec<crate::db::repositories::org_membership::UserOrgInfo>, AppError> {
        self.org_membership_repo
            .list_user_orgs_full(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

    /// 构建 Skill 读取可见性判定所需的调用者快照。
    ///
    /// 复用 `build_context` 的 5 秒缓存；额外查询用户组织所属的 tenant。
    pub async fn build_skill_read_access(
        &self,
        identity_id: Uuid,
    ) -> Result<SkillReadAccess, AppError> {
        let ctx = self.build_context(identity_id).await?;

        let org_ids: HashSet<Uuid> = ctx.org_roles.iter().map(|(id, _)| *id).collect();
        let group_ids: HashSet<Uuid> = ctx.group_roles.iter().map(|(id, _)| *id).collect();
        let tenant_admin_ids: HashSet<Uuid> = ctx
            .tenant_roles
            .iter()
            .filter(|(_, role)| role == "tenant_admin")
            .map(|(id, _)| *id)
            .collect();
        let tenant_ids: HashSet<Uuid> = self
            .org_membership_repo
            .list_user_tenant_ids(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?
            .into_iter()
            .collect();

        Ok(SkillReadAccess {
            identity_id,
            is_super_admin: ctx.system_roles.contains("super_admin"),
            is_market_admin: ctx.system_roles.contains("marketplace_admin")
                || ctx.system_roles.contains("marketplace_reviewer"),
            org_ids,
            group_ids,
            tenant_ids,
            tenant_admin_ids,
        })
    }

    /// 使用已构建的调用者快照判断 Skill 是否可读（仅按需查询 group/tenant 关联）。
    pub async fn can_read_skill_with_access(
        &self,
        access: &SkillReadAccess,
        skill: &SkillReadFields<'_>,
    ) -> bool {
        if access.is_super_admin {
            return true;
        }

        let needs_group = skill.visibility == "group_visible" && !access.group_ids.is_empty();
        let skill_group_ids = if needs_group {
            match self.group_repo.list_group_ids_for_skill(skill.id).await {
                Ok(ids) => ids,
                Err(e) => {
                    tracing::error!(
                        identity_id = %access.identity_id,
                        skill_id = skill.id,
                        error = %e,
                        "Failed to load group associations for Read permission"
                    );
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        let skill_tenant_id = match skill.tenant_id {
            Some(tenant_id) => Some(tenant_id),
            None if skill.owner_type == "organization" => match skill.owner_id {
                Some(org_id) => match self.org_membership_repo.get_org_tenant_id(org_id).await {
                    Ok(tenant_id) => tenant_id,
                    Err(e) => {
                        tracing::error!(
                            identity_id = %access.identity_id,
                            org_id = %org_id,
                            error = %e,
                            "Failed to resolve organization tenant for Read permission"
                        );
                        None
                    }
                },
                None => None,
            },
            None => None,
        };

        evaluate_skill_read(access, skill, &skill_group_ids, skill_tenant_id)
    }

    /// 判断身份是否可以读取某个 Skill（REST/MCP 共用的单一判定）。
    pub async fn can_read_skill(&self, identity_id: Uuid, skill: &crate::models::Skill) -> bool {
        let fields = SkillReadFields::from(skill);
        self.can_read_skill_fields(identity_id, &fields).await
    }

    /// 判断身份是否可以读取给定字段描述的 Skill。
    ///
    /// DB 查询失败时按不可见处理并记录日志（不放大可见范围）。
    pub async fn can_read_skill_fields(
        &self,
        identity_id: Uuid,
        skill: &SkillReadFields<'_>,
    ) -> bool {
        match self.build_skill_read_access(identity_id).await {
            Ok(access) => self.can_read_skill_with_access(&access, skill).await,
            Err(e) => {
                tracing::error!(
                    identity_id = %identity_id,
                    error = %e,
                    "Failed to build skill read access; denying read"
                );
                false
            }
        }
    }

    /// 校验当前用户是否可以对指定 Skill 执行某个操作
    /// 返回 Ok(()) 表示有权限，Err 返回无权限原因描述
    pub async fn check_skill_permission(
        &self,
        identity_id: Uuid,
        skill_owner_type: &str,
        skill_owner_id: Option<Uuid>,
        skill_author_identity_id: Option<Uuid>,
        skill_status: &str,
        skill_visibility: &str,
        skill_marketplace_status: Option<&str>,
        skill_tenant_id: Option<Uuid>,
        skill_id: Option<&str>,
        action: SkillAction,
    ) -> Result<(), String> {
        // 1. 超级管理员（system_role_assignments 表）拥有所有权限
        match self.is_super_admin(identity_id).await {
            Ok(true) => return Ok(()),
            Err(e) => {
                tracing::error!(
                    identity_id = %identity_id,
                    error = %e,
                    "Failed to check super_admin role, falling through to other checks"
                );
            }
            _ => {}
        }

        // 2. tenant_admin 仅对其管理租户下的 skill 拥有全部权限
        if let Some(tenant_id) = skill_tenant_id {
            match self.is_tenant_admin_of(identity_id, tenant_id).await {
                Ok(true) => return Ok(()),
                Err(e) => {
                    tracing::error!(
                        identity_id = %identity_id,
                        tenant_id = %tenant_id,
                        error = %e,
                        "Failed to check tenant_admin for skill permission"
                    );
                }
                _ => {}
            }
        }

        // 辅助：是否是 Skill 的所有者
        let is_owner = skill_owner_type == "user"
            && (skill_owner_id == Some(identity_id)
                || skill_author_identity_id == Some(identity_id));

        match action {
            SkillAction::Read => {
                let fields = SkillReadFields {
                    id: skill_id.unwrap_or_default(),
                    owner_type: skill_owner_type,
                    owner_id: skill_owner_id,
                    tenant_id: None,
                    author_identity_id: skill_author_identity_id,
                    status: skill_status,
                    visibility: skill_visibility,
                    marketplace_status: skill_marketplace_status,
                };
                if self.can_read_skill_fields(identity_id, &fields).await {
                    Ok(())
                } else {
                    Err("无权访问此 Skill".to_string())
                }
            }
            SkillAction::Update => {
                // 个人所有者可写
                if is_owner {
                    return Ok(());
                }
                // 组织 Skill：Admin+ 可编辑任何，Developer 可编辑自己创建的（RBAC own scope）
                if skill_owner_type == "organization" {
                    if let Some(org_id) = skill_owner_id {
                        match self.get_org_role(identity_id, org_id).await {
                            Ok(Some(role)) if role >= OrgRole::Admin => return Ok(()),
                            Ok(Some(role)) if role >= OrgRole::Developer => {
                                // Developer own scope：只能编辑自己创建的
                                if skill_author_identity_id == Some(identity_id) {
                                    return Ok(());
                                }
                            }
                            Ok(Some(role)) => {
                                tracing::warn!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    role = %role,
                                    "Update denied: role too low (need >= Developer)"
                                );
                            }
                            Ok(None) => {
                                tracing::warn!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    "Update denied: user is not a member of this org"
                                );
                            }
                            Err(e) => {
                                tracing::error!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    error = %e,
                                    "Failed to get org role for Update permission"
                                );
                            }
                        }
                    }
                } else {
                    tracing::warn!(
                        identity_id = %identity_id,
                        owner_type = %skill_owner_type,
                        "Update denied: skill owner_type is not 'user' or 'organization'"
                    );
                }
                Err("无权修改此 Skill".to_string())
            }
            SkillAction::SubmitReview => {
                // 个人所有者可提交审核
                if is_owner {
                    return Ok(());
                }
                // 组织 Developer 及以上可提交审核（RBAC: Developer+, org scope）
                if skill_owner_type == "organization" {
                    if let Some(org_id) = skill_owner_id {
                        match self.get_org_role(identity_id, org_id).await {
                            Ok(Some(role)) if role >= OrgRole::Developer => return Ok(()),
                            Ok(Some(role)) => {
                                tracing::warn!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    role = %role,
                                    "SubmitReview denied: role too low (need >= Developer)"
                                );
                            }
                            Ok(None) => {
                                tracing::warn!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    "SubmitReview denied: user is not a member of this org"
                                );
                            }
                            Err(e) => {
                                tracing::error!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    error = %e,
                                    "Failed to get org role for SubmitReview permission"
                                );
                            }
                        }
                    } else {
                        tracing::warn!(
                            identity_id = %identity_id,
                            owner_type = %skill_owner_type,
                            "SubmitReview denied: organization skill has no owner_id"
                        );
                    }
                } else {
                    tracing::warn!(
                        identity_id = %identity_id,
                        owner_type = %skill_owner_type,
                        "SubmitReview denied: skill owner_type is not 'user' or 'organization'"
                    );
                }
                Err("无权提交审核".to_string())
            }
            SkillAction::Delete => {
                // 个人所有者可删除
                if is_owner {
                    return Ok(());
                }
                // 组织 Skill：Admin+ 可删除任何，Developer 可删除自己创建的（RBAC own scope）
                if skill_owner_type == "organization" {
                    if let Some(org_id) = skill_owner_id {
                        match self.get_org_role(identity_id, org_id).await {
                            Ok(Some(role)) if role >= OrgRole::Admin => return Ok(()),
                            Ok(Some(role)) if role >= OrgRole::Developer => {
                                // Developer own scope：只能删除自己创建的
                                if skill_author_identity_id == Some(identity_id) {
                                    return Ok(());
                                }
                            }
                            Ok(_) => {}
                            Err(e) => {
                                tracing::error!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    error = %e,
                                    "Failed to get org role for Delete permission"
                                );
                            }
                        }
                    }
                }
                Err("无权删除此 Skill".to_string())
            }
            SkillAction::Approve | SkillAction::Reject => {
                // 组织 Skill：不能审核自己的，需要组织内 Reviewer 及以上审核
                if skill_owner_type == "organization" {
                    if is_owner || skill_author_identity_id == Some(identity_id) {
                        return Err("不能审核自己创建的 Skill".to_string());
                    }
                    if let Some(org_id) = skill_owner_id {
                        match self.get_org_role(identity_id, org_id).await {
                            Ok(Some(role)) if role >= OrgRole::Reviewer => return Ok(()),
                            Ok(_) => {}
                            Err(e) => {
                                tracing::error!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    error = %e,
                                    "Failed to get org role for Approve/Reject permission"
                                );
                            }
                        }
                    }
                    return Err("无权审核此 Skill，需要组织 Reviewer 及以上权限".to_string());
                }
                // 个人 Skill：所有者可直接审核
                if is_owner {
                    return Ok(());
                }
                Err("无权审核此 Skill".to_string())
            }
            SkillAction::Publish => {
                if is_owner {
                    return Ok(());
                }
                if skill_owner_type == "organization" {
                    if let Some(org_id) = skill_owner_id {
                        match self.get_org_role(identity_id, org_id).await {
                            Ok(Some(role)) if role >= OrgRole::Admin => return Ok(()),
                            Ok(_) => {}
                            Err(e) => {
                                tracing::error!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    error = %e,
                                    "Failed to get org role for Publish permission"
                                );
                            }
                        }
                    }
                }
                Err("无权发布此 Skill".to_string())
            }
            SkillAction::PublishToMarketplace => {
                if is_owner {
                    return Ok(());
                }
                if skill_owner_type == "organization" {
                    if let Some(org_id) = skill_owner_id {
                        match self.get_org_role(identity_id, org_id).await {
                            Ok(Some(role)) if role >= OrgRole::Admin => return Ok(()),
                            Ok(_) => {}
                            Err(e) => {
                                tracing::error!(
                                    identity_id = %identity_id,
                                    org_id = %org_id,
                                    error = %e,
                                    "Failed to get org role for PublishToMarketplace permission"
                                );
                            }
                        }
                    }
                }
                Err("无权提交此 Skill 到市场".to_string())
            }
        }
    }

    pub async fn build_context(&self, identity_id: Uuid) -> Result<PermissionContext, AppError> {
        // 5 秒 TTL 缓存：同一用户短时间内的多次请求共享同一个 context
        {
            let cache = self.context_cache.lock().await;
            if let Some(entry) = cache.get(&identity_id) {
                if entry.cached_at.elapsed().as_secs() < Self::CONTEXT_CACHE_TTL_S {
                    return Ok(entry.ctx.clone());
                }
            }
        }

        let system_assignments = self
            .system_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;

        let system_roles: HashSet<String> = system_assignments
            .into_iter()
            .map(|a| a.role_name)
            .collect();

        let tenant_assignments = self
            .tenant_role_repo
            .find_by_identity(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;

        let tenant_roles: Vec<(Uuid, String)> = tenant_assignments
            .into_iter()
            .map(|a| (a.tenant_id, a.role_name))
            .collect();

        let org_memberships = self
            .org_membership_repo
            .list_user_organizations(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;

        let org_roles: Vec<(Uuid, String)> = org_memberships
            .into_iter()
            .map(|(org_id, role)| (org_id, role))
            .collect();

        let group_roles = self
            .group_repo
            .list_user_group_memberships(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))?;

        let ctx = PermissionContext {
            identity_id,
            system_roles,
            tenant_roles,
            org_roles,
            group_roles,
        };

        // 写入缓存
        {
            let mut cache = self.context_cache.lock().await;
            cache.insert(
                identity_id,
                ContextCacheEntry {
                    ctx: ctx.clone(),
                    cached_at: std::time::Instant::now(),
                },
            );
        }

        Ok(ctx)
    }

    pub async fn has_permission(
        &self,
        ctx: &PermissionContext,
        permission_code: &str,
        resource: Option<&ResourceScope>,
    ) -> Result<bool, AppError> {
        if ctx.system_roles.contains("super_admin") {
            return Ok(true);
        }

        let mut role_entries: Vec<(String, String, Option<Uuid>)> = Vec::new();

        for role_name in &ctx.system_roles {
            role_entries.push(("system".to_string(), role_name.clone(), None));
        }

        // tenant-level roles: scope restriction "tenant" checks against resource.tenant_id
        for (tenant_id, role_name) in &ctx.tenant_roles {
            role_entries.push(("tenant".to_string(), role_name.clone(), Some(*tenant_id)));
        }

        for (org_id, role_name) in &ctx.org_roles {
            role_entries.push(("organization".to_string(), role_name.clone(), Some(*org_id)));
        }

        for (group_id, role_name) in &ctx.group_roles {
            role_entries.push(("group".to_string(), role_name.clone(), Some(*group_id)));
        }

        for (role_level, role_name, scope_id) in &role_entries {
            let perms = self
                .role_permission_repo
                .list_by_role(role_level, role_name)
                .await
                .map_err(|e| AppError::InternalError(e.to_string()))?;

            for perm in &perms {
                if perm.permission_code != permission_code {
                    continue;
                }

                if let Some(resource) = resource {
                    match perm.scope_restriction.as_str() {
                        "none" => {}
                        "own" => {
                            if let Some(author_id) = resource.author_identity_id {
                                if author_id != ctx.identity_id {
                                    continue;
                                }
                            }
                        }
                        "tenant" => {
                            if let Some(scope_tenant_id) = scope_id {
                                if let Some(resource_tenant_id) = resource.tenant_id {
                                    if *scope_tenant_id != resource_tenant_id {
                                        continue;
                                    }
                                } else if let Some(owner_id) = resource.owner_id {
                                    // fallback: check if resource owner_id matches scope tenant
                                    if *scope_tenant_id != owner_id {
                                        continue;
                                    }
                                }
                            }
                        }
                        "org" => {
                            if let Some(scope_org_id) = scope_id {
                                if let Some(resource_org_id) = resource.organization_id {
                                    if *scope_org_id != resource_org_id {
                                        continue;
                                    }
                                } else if let Some(owner_id) = resource.owner_id {
                                    if *scope_org_id != owner_id {
                                        continue;
                                    }
                                }
                            }
                        }
                        "group" => {
                            if let Some(scope_group_id) = scope_id {
                                if let Some(resource_group_id) = resource.group_id {
                                    if *scope_group_id != resource_group_id {
                                        continue;
                                    }
                                } else if let Some(owner_id) = resource.owner_id {
                                    if *scope_group_id != owner_id {
                                        continue;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }

                if role_level == "group" {
                    if let Some(current_group_id) = scope_id {
                        let override_result = self
                            .group_perm_override_repo
                            .find_by_group_role_permission(
                                *current_group_id,
                                role_name,
                                permission_code,
                            )
                            .await
                            .map_err(|e| AppError::InternalError(e.to_string()))?;

                        match override_result {
                            Some(ov) if ov.granted => return Ok(true),
                            Some(_) => continue, // override denied: skip this role
                            None => {
                                // 无 override 记录时默认允许（向后兼容）
                                return Ok(true);
                            }
                        }
                    }
                }

                return Ok(true);
            }
        }

        Ok(false)
    }

    pub async fn can_edit_skill(
        &self,
        ctx: &PermissionContext,
        skill_owner_type: &str,
        skill_owner_id: Option<Uuid>,
    ) -> Result<bool, AppError> {
        if skill_owner_type == "user" {
            return Ok(skill_owner_id == Some(ctx.identity_id));
        }

        if ctx.system_roles.contains("super_admin") {
            return Ok(true);
        }

        if skill_owner_type == "organization" {
            let resource = skill_owner_id.map(|org_id| ResourceScope {
                owner_type: Some("organization".to_string()),
                owner_id: Some(org_id),
                author_identity_id: None,
                tenant_id: None,
                organization_id: Some(org_id),
                group_id: None,
            });

            if self
                .has_permission(ctx, "skill:update", resource.as_ref())
                .await?
            {
                return Ok(true);
            }
        }

        Ok(false)
    }

    pub async fn can_create_skill(
        &self,
        ctx: &PermissionContext,
        owner_type: &str,
        target_org_id: Option<Uuid>,
    ) -> Result<bool, AppError> {
        if owner_type == "user" {
            return Ok(true);
        }

        if owner_type == "organization" {
            if let Some(org_id) = target_org_id {
                let resource = Some(ResourceScope {
                    owner_type: Some("organization".to_string()),
                    owner_id: Some(org_id),
                    author_identity_id: None,
                    tenant_id: None,
                    organization_id: Some(org_id),
                    group_id: None,
                });

                return self
                    .has_permission(ctx, "skill:create", resource.as_ref())
                    .await;
            }
            return Ok(false);
        }

        Ok(false)
    }

    /// 收集当前用户所有可用的 permission_code 列表（用于前端权限刷新）
    pub async fn collect_all_permissions(
        &self,
        ctx: &PermissionContext,
    ) -> Result<Vec<String>, AppError> {
        Ok(self
            .collect_permission_scopes(ctx)
            .await?
            .into_keys()
            .collect())
    }

    /// 返回 permission_code -> scope_restriction（own/global/...）。
    pub async fn collect_permission_scopes(
        &self,
        ctx: &PermissionContext,
    ) -> Result<std::collections::HashMap<String, String>, AppError> {
        let mut codes = std::collections::HashMap::new();

        if ctx.system_roles.contains("super_admin") {
            codes.insert("*".to_string(), "global".to_string());
            codes.insert("system:admin:access".to_string(), "global".to_string());
            return Ok(codes);
        }

        // 收集所有 (role_level, role_name) 对
        let mut role_entries: Vec<(String, String)> = Vec::new();
        for role_name in &ctx.system_roles {
            role_entries.push(("system".to_string(), role_name.clone()));
        }
        for (_, role_name) in &ctx.tenant_roles {
            role_entries.push(("tenant".to_string(), role_name.clone()));
        }
        for (_, role_name) in &ctx.org_roles {
            role_entries.push(("organization".to_string(), role_name.clone()));
        }
        for (_, role_name) in &ctx.group_roles {
            role_entries.push(("group".to_string(), role_name.clone()));
        }
        // 所有已认证用户都有 personal 级别的 user 角色权限
        role_entries.push(("personal".to_string(), "user".to_string()));

        // 一次 SQL 批量查询替代 N 次逐个查询
        if !role_entries.is_empty() {
            let perms = self
                .role_permission_repo
                .list_by_roles_batch(&role_entries)
                .await
                .map_err(|e| AppError::InternalError(e.to_string()))?;
            for perm in &perms {
                codes.insert(perm.permission_code.clone(), perm.scope_restriction.clone());
            }
        }

        Ok(codes)
    }

    /// 用户所属租户（组织归属 + 租户角色），用于团队可见性与隔离判断。
    pub async fn get_user_tenant_ids(
        &self,
        identity_id: Uuid,
    ) -> Result<Vec<Uuid>, AppError> {
        self.org_membership_repo
            .list_user_tenant_ids(identity_id)
            .await
            .map_err(|e| AppError::InternalError(e.to_string()))
    }

}

#[cfg(test)]
mod tests {
    use super::{evaluate_skill_read, tenant_admin_covers, SkillReadAccess, SkillReadFields};
    use std::collections::HashSet;
    use uuid::Uuid;

    fn access(identity_id: Uuid) -> SkillReadAccess {
        SkillReadAccess {
            identity_id,
            is_super_admin: false,
            is_market_admin: false,
            org_ids: HashSet::new(),
            group_ids: HashSet::new(),
            tenant_ids: HashSet::new(),
            tenant_admin_ids: HashSet::new(),
        }
    }

    fn skill<'a>(
        owner_type: &'a str,
        owner_id: Option<Uuid>,
        visibility: &'a str,
        status: &'a str,
    ) -> SkillReadFields<'a> {
        SkillReadFields {
            id: "skill-test-1.0.0",
            owner_type,
            owner_id,
            tenant_id: None,
            author_identity_id: None,
            status,
            visibility,
            marketplace_status: None,
        }
    }

    #[test]
    fn super_admin_reads_everything() {
        let mut ctx = access(Uuid::new_v4());
        ctx.is_super_admin = true;
        let private = skill("user", Some(Uuid::new_v4()), "private", "draft");
        assert!(evaluate_skill_read(&ctx, &private, &[], None));
    }

    #[test]
    fn published_marketplace_is_public() {
        let ctx = access(Uuid::new_v4());
        let public = skill(
            "organization",
            Some(Uuid::new_v4()),
            "marketplace",
            "published",
        );
        assert!(evaluate_skill_read(&ctx, &public, &[], None));

        let draft = skill("organization", Some(Uuid::new_v4()), "marketplace", "draft");
        assert!(!evaluate_skill_read(&ctx, &draft, &[], None));
    }

    #[test]
    fn personal_owner_and_author_can_read_private() {
        let owner = Uuid::new_v4();
        let author = Uuid::new_v4();
        let stranger = Uuid::new_v4();

        let mut owned = skill("user", Some(owner), "private", "draft");
        assert!(evaluate_skill_read(&access(owner), &owned, &[], None));

        owned.owner_id = Some(Uuid::new_v4());
        owned.author_identity_id = Some(author);
        assert!(evaluate_skill_read(&access(author), &owned, &[], None));
        assert!(!evaluate_skill_read(&access(stranger), &owned, &[], None));
    }

    #[test]
    fn org_member_reads_org_skill_any_visibility() {
        let org_id = Uuid::new_v4();
        let member = Uuid::new_v4();
        let mut ctx = access(member);
        ctx.org_ids.insert(org_id);

        for visibility in ["private", "org_visible", "group_visible"] {
            let org_skill = skill("organization", Some(org_id), visibility, "draft");
            assert!(
                evaluate_skill_read(&ctx, &org_skill, &[], None),
                "org member should read {visibility} org skill"
            );
        }

        let stranger = access(Uuid::new_v4());
        let org_skill = skill("organization", Some(org_id), "org_visible", "draft");
        assert!(!evaluate_skill_read(&stranger, &org_skill, &[], None));
    }

    #[test]
    fn group_visible_requires_group_intersection() {
        let group_id = Uuid::new_v4();
        let member = Uuid::new_v4();
        let mut ctx = access(member);
        ctx.group_ids.insert(group_id);

        let group_skill = skill(
            "organization",
            Some(Uuid::new_v4()),
            "group_visible",
            "published",
        );
        assert!(evaluate_skill_read(&ctx, &group_skill, &[group_id], None));

        let other_group = Uuid::new_v4();
        assert!(!evaluate_skill_read(
            &ctx,
            &group_skill,
            &[other_group],
            None
        ));

        // 非 group_visible 的 Skill 不因 group 关联而可见
        let private = skill("organization", Some(Uuid::new_v4()), "private", "draft");
        assert!(!evaluate_skill_read(&ctx, &private, &[group_id], None));
    }

    #[test]
    fn tenant_visible_requires_matching_org_tenant() {
        let tenant_id = Uuid::new_v4();
        let mut ctx = access(Uuid::new_v4());
        ctx.tenant_ids.insert(tenant_id);

        let tenant_skill = skill(
            "organization",
            Some(Uuid::new_v4()),
            "tenant_visible",
            "published",
        );
        assert!(evaluate_skill_read(
            &ctx,
            &tenant_skill,
            &[],
            Some(tenant_id)
        ));

        let other_tenant = Uuid::new_v4();
        assert!(!evaluate_skill_read(
            &ctx,
            &tenant_skill,
            &[],
            Some(other_tenant)
        ));
        assert!(!evaluate_skill_read(&ctx, &tenant_skill, &[], None));
    }

    #[test]
    fn tenant_admin_reads_skills_in_managed_tenant() {
        let tenant_id = Uuid::new_v4();
        let mut ctx = access(Uuid::new_v4());
        ctx.tenant_admin_ids.insert(tenant_id);

        let org_skill = skill("organization", Some(Uuid::new_v4()), "private", "draft");
        assert!(evaluate_skill_read(&ctx, &org_skill, &[], Some(tenant_id)));

        let user_skill = skill("user", Some(Uuid::new_v4()), "private", "draft");
        assert!(!evaluate_skill_read(
            &ctx,
            &user_skill,
            &[],
            Some(tenant_id)
        ));

        let mut tenant_shared = skill("user", Some(Uuid::new_v4()), "tenant_visible", "published");
        tenant_shared.tenant_id = Some(tenant_id);
        assert!(evaluate_skill_read(
            &ctx,
            &tenant_shared,
            &[],
            Some(tenant_id)
        ));
    }

    #[test]
    fn shared_requires_published() {
        let ctx = access(Uuid::new_v4());
        let shared = skill("organization", Some(Uuid::new_v4()), "shared", "published");
        assert!(evaluate_skill_read(&ctx, &shared, &[], None));

        let draft = skill("organization", Some(Uuid::new_v4()), "shared", "draft");
        assert!(!evaluate_skill_read(&ctx, &draft, &[], None));
    }

    #[test]
    fn marketplace_admin_reads_submitted_skills() {
        let mut ctx = access(Uuid::new_v4());
        ctx.is_market_admin = true;

        let mut submitted = skill("user", Some(Uuid::new_v4()), "private", "draft");
        submitted.marketplace_status = Some("pending_review");
        assert!(evaluate_skill_read(&ctx, &submitted, &[], None));

        let not_submitted = skill("user", Some(Uuid::new_v4()), "private", "draft");
        assert!(!evaluate_skill_read(&ctx, &not_submitted, &[], None));
    }

    #[test]
    fn covers_matching_tenant_admin() {
        let tid = Uuid::new_v4();
        let assignments = vec![(tid, "tenant_admin".to_string())];
        assert!(tenant_admin_covers(&assignments, Some(tid)));
    }

    #[test]
    fn does_not_cover_other_tenant() {
        let tid = Uuid::new_v4();
        let other = Uuid::new_v4();
        let assignments = vec![(tid, "tenant_admin".to_string())];
        assert!(!tenant_admin_covers(&assignments, Some(other)));
    }

    #[test]
    fn does_not_cover_none_tenant() {
        let tid = Uuid::new_v4();
        let assignments = vec![(tid, "tenant_admin".to_string())];
        assert!(!tenant_admin_covers(&assignments, None));
    }

    #[test]
    fn covers_when_any_of_multiple_tenants_matches() {
        let tid = Uuid::new_v4();
        let other = Uuid::new_v4();
        let assignments = vec![
            (other, "tenant_reviewer".to_string()),
            (tid, "tenant_admin".to_string()),
        ];
        assert!(tenant_admin_covers(&assignments, Some(tid)));
    }

    #[test]
    fn does_not_cover_non_tenant_admin_roles() {
        let tid = Uuid::new_v4();
        let assignments = vec![
            (tid, "tenant_reviewer".to_string()),
            (tid, "tenant_member".to_string()),
        ];
        assert!(!tenant_admin_covers(&assignments, Some(tid)));
    }

    #[test]
    fn empty_assignments_never_cover() {
        assert!(!tenant_admin_covers(&[], Some(Uuid::new_v4())));
        assert!(!tenant_admin_covers(&[], None));
    }

}
