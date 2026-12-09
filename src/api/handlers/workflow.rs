//! 技能工作流 handlers (审核/发布/回滚)

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::helpers::{
    check_skill_perm, check_skill_perm_db, record_transition, reindex_skill,
    require_marketplace_admin_for_skill, require_marketplace_admin_only, resolve_skill_scope,
    resolve_skill_tenant, ApiState,
};
use crate::api::error::ApiError;
use crate::api::jwt::{AgentContext, SCOPE_SKILLS_WRITE};

pub async fn submit_review_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::SubmitSkillReviewBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let AgentContext {
        subject,
        identity_id,
        ..
    } = agent_context;
    // RBAC 权限校验：需要 SubmitReview 权限
    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;
    check_skill_perm(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::SubmitReview,
    )
    .await?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    skill_repo
        .update_status(&skill_id, "pending_review", None, body.comment.as_deref())
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to submit skill for review: {}", e)))?;

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some(skill.status.clone()),
            to_status: Some("pending_review".to_string()),
            market_from: skill.marketplace_status.clone(),
            market_to: skill.marketplace_status.clone(),
            action: "submit_review".to_string(),
            actor_id: identity_id,
            reason: body.comment.clone(),
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(subject),
                action: "skill_submitted_for_review".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({"comment": body.comment}),
            },
            tenant_id,
            organization_id,
        )
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(crate::api::models::SkillReviewResponse {
            message: "Skill submitted for review".to_string(),
            skill_id,
        }),
    ))
}

pub async fn publish_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::PublishSkillBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let AgentContext {
        subject,
        identity_id,
        ..
    } = agent_context;
    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;

    // RBAC 权限校验：需要 Publish 权限（仅做内部发布）
    check_skill_perm_db(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Publish,
    )
    .await?;

    if skill.status != "approved" {
        return Err(ApiError::BadRequest(
            "Skill must be approved before publishing".to_string(),
        ));
    }

    // 根据 scope 设置 visibility
    let visibility = match body.scope.as_str() {
        "private" => "private",
        "group" => "group_visible",
        "organization" => "org_visible",
        "tenant" => "tenant_visible",
        _ => {
            return Err(ApiError::BadRequest(
                "Invalid scope. Must be 'private', 'group', 'organization', or 'tenant'"
                    .to_string(),
            ))
        }
    };

    // 顺序：先补齐发布产物，再单事务切换状态/可见性，最后尽力写审计。
    // 确保 release tarball 存在（审核通过时已生成，此处兜底；失败不阻断发布）
    let release_path = state
        .skill_git
        .releases_dir()
        .join(&skill.name)
        .join(format!("v{}.tar.gz", skill.version));
    if !release_path.exists() {
        if let Err(e) = state
            .skill_git
            .generate_release_tarball(&skill.name, &skill.version)
        {
            tracing::warn!(
                "Failed to generate release tarball for {} v{}: {}",
                skill.name,
                skill.version,
                e
            );
        }
    }

    // 单事务完成 status + visibility + 旧版本 is_current，避免只改一半。
    let published = skill_repo
        .publish_approved_skill(&skill_id, &skill.name, visibility)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to publish skill: {}", e)))?;
    if !published {
        return Err(ApiError::Conflict(
            "Skill status changed concurrently; publish aborted".to_string(),
        ));
    }

    reindex_skill(&state, &skill_id).await;

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some("approved".to_string()),
            to_status: Some("published".to_string()),
            market_from: skill.marketplace_status.clone(),
            market_to: skill.marketplace_status.clone(),
            action: "publish".to_string(),
            actor_id: identity_id,
            reason: None,
        },
    )
    .await;

    // 发布已成功，审计失败只告警，不能返回 500 掩盖已生效的状态。
    if let Err(e) = state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(subject),
                action: "skill_published".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "scope": body.scope,
                    "visibility": visibility
                }),
            },
            tenant_id,
            organization_id,
        )
        .await
    {
        tracing::warn!("Failed to write publish audit log for {}: {}", skill_id, e);
    }

    Ok((
        StatusCode::OK,
        Json(crate::api::models::SkillReviewResponse {
            message: "Skill published successfully".to_string(),
            skill_id,
        }),
    ))
}

/// POST /api/v1/skills/:skill_name/rollback — 版本回退（创建新版本，走审核流程）
/// 权限：skill 的作者或组织成员（与上传新版本一致）
/// 流程：Git checkout 目标 tag → commit（不打 tag）→ 创建 pending_review skill → 等待审核
pub async fn rollback_skill_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    axum::extract::Path((skill_name,)): axum::extract::Path<(String,)>,
    Json(body): Json<crate::api::models::RollbackSkillBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let identity_id = agent_context.require_identity()?;

    let pool = state.agent_repo.pool().clone();
    let skill_repo = crate::db::repositories::skill::SkillRepository::new(pool.clone());
    let version_repo = crate::db::repositories::version::VersionRepository::new(pool);

    // 1. 获取当前最新版本的 owner 信息，并校验权限（作者或组织成员）
    let skill_list = skill_repo
        .list_by_name(&skill_name)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to lookup skill: {}", e)))?;
    let latest = skill_list
        .first()
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_name)))?;

    // 权限校验：必须是作者或组织成员
    let is_author = latest.author_identity_id == Some(identity_id);
    let is_owner_user = latest.owner_type == "user" && latest.owner_id == Some(identity_id);
    if !is_author && !is_owner_user {
        // 检查是否为组织成员
        let org_ids = state
            .permission
            .get_user_org_ids(identity_id)
            .await
            .unwrap_or_default();
        let is_org_member = latest.owner_type == "organization"
            && latest.owner_id.map_or(false, |oid| org_ids.contains(&oid));
        if !is_org_member {
            return Err(ApiError::Forbidden(
                "Only the skill author or organization member can rollback".to_string(),
            ));
        }
    }

    // 2. 检查 License 技能配额（仅当配置了 License 文件时生效，写入新版本行前）
    let license = crate::services::LicenseService::new();
    if license.is_configured() {
        let current = skill_repo
            .count()
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        license.can_create_skill(current)?;
    }

    // 3. 执行 Git 回退：从 tag 恢复文件 + commit only（不打 tag） + 写入 skill_versions
    let result = state
        .skill_git
        .rollback_version_commit_only(&skill_name, &body.version, identity_id, &version_repo)
        .await
        .map_err(|e| match e {
            crate::models::error::AppError::SkillNotFound(_) => ApiError::NotFound(format!(
                "Version {} not found for skill {}",
                body.version, skill_name
            )),
            other => ApiError::BadRequest(format!("Rollback failed: {}", other)),
        })?;

    // 4. 读取恢复后的 SKILL.md 获取元数据
    let repo_dir = state.skill_git.repo_path(&skill_name);
    let skill_md_content = std::fs::read_to_string(repo_dir.join("SKILL.md"))
        .map_err(|e| ApiError::InternalError(format!("Failed to read restored SKILL.md: {}", e)))?;
    let meta = crate::services::skill_git::parse_skill_md_frontmatter(&skill_md_content)
        .map_err(|e| ApiError::BadRequest(format!("Failed to parse restored SKILL.md: {}", e)))?;

    // 5. 通过 RegistryService 创建新版本的 skill 记录（状态为 pending_review）
    let tenant_id =
        resolve_skill_tenant(&state, identity_id, &latest.owner_type, latest.owner_id).await?;
    let new_skill = crate::models::skill::NewSkill {
        tenant_id,
        name: skill_name.clone(),
        description: meta.description,
        tags: meta.tags,
        content: skill_md_content,
        version: result.new_version.clone(),
        git_url: None,
        visibility: Some(
            skill_list
                .iter()
                .find_map(|s| match s.visibility.as_str() {
                    "private" => Some(crate::models::skill_policy::Visibility::Private),
                    "org_visible" => Some(crate::models::skill_policy::Visibility::OrgVisible),
                    "marketplace" => Some(crate::models::skill_policy::Visibility::Marketplace),
                    "shared" => Some(crate::models::skill_policy::Visibility::Shared),
                    _ => None,
                })
                .unwrap_or(crate::models::skill_policy::Visibility::OrgVisible),
        ),
        tools: None,
        owner_type: latest.owner_type.clone(),
        owner_id: latest.owner_id,
        author_identity_id: Some(identity_id),
    };
    let skill = state
        .registry
        .create_skill(new_skill, &agent_context.subject, &state.search)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to create rolled-back skill: {}", e)))?;

    // 6. 审计日志
    state
        .audit_repo
        .create(crate::db::repositories::audit::NewAuditLog {
            agent_id: Some(agent_context.subject),
            action: "skill_rollback".to_string(),
            resource_type: "skill".to_string(),
            resource_id: Some(skill.id.clone()),
            details: serde_json::json!({
                "skill_name": skill_name,
                "from_version": result.from_version,
                "target_version": result.target_version,
                "new_version": result.new_version,
            }),
        })
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "message": format!(
                "Skill {} rollback from {} to {} submitted for review (new version: {})",
                skill_name, result.from_version, result.target_version, result.new_version
            ),
            "skill_name": skill_name,
            "from_version": result.from_version,
            "target_version": result.target_version,
            "new_version": result.new_version,
            "skill_id": skill.id,
        })),
    ))
}

/// POST /api/v1/admin/skills/:id/unpublish — 管理员下架已发布的 Skill
/// 新逻辑: 将 marketplace_status 设为 'delisted'，保留 internal status 不变
pub async fn admin_unpublish_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    require_marketplace_admin_only(&state, &agent_context).await?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;

    // 条件迁移: listed -> delisted，同一条 SQL 从 pre_marketplace_visibility 恢复可见性。
    // 与作者直接下架共用 delist_marketplace；admin_unpublished 不再写入（保留列与读兼容）。
    let delisted = skill_repo
        .delist_marketplace(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to delist skill: {}", e)))?;
    if !delisted {
        return Err(ApiError::Conflict(
            "Only listed marketplace skills can be delisted".to_string(),
        ));
    }
    reindex_skill(&state, &skill_id).await;
    let pre_visibility = skill
        .pre_marketplace_visibility
        .as_deref()
        .unwrap_or("private");

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some(skill.status.clone()),
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("delisted".to_string()),
            action: "admin_unpublish".to_string(),
            actor_id: agent_context.identity_id,
            reason: None,
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(agent_context.subject),
                action: "skill_unpublished".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "previous_marketplace_status": "listed",
                    "new_marketplace_status": "delisted",
                    "restored_visibility": pre_visibility,
                }),
            },
            tenant_id,
            organization_id,
        )
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "message": format!("Skill {} delisted from marketplace", skill.name),
            "skill_id": skill_id,
            "marketplace_status": "delisted",
        })),
    ))
}

/// POST /api/v1/admin/skills/:id/publish — 管理员直接上架 Skill 到市场（绕过审核）
/// 新逻辑: 使用 marketplace_status 而不是 visibility
pub async fn admin_publish_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let admin_identity = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, false).await?;

    // 已在市场则直接拒绝：避免无谓的 tag/版本 upsert。
    if skill.marketplace_status.as_deref() == Some("listed") {
        return Err(ApiError::BadRequest(format!(
            "Skill {} is already listed on marketplace",
            skill.name
        )));
    }

    // 顺序：先确保本地仓库存在（含 SKILL.md commit），再 tag / 版本记录，最后单事务上架。
    // 仓库或 tag 失败直接返回，状态（status/marketplace_status/visibility）保持不变。
    state
        .skill_git
        .ensure_repo_with_content(&skill.name, &skill.content)
        .map_err(|e| {
            ApiError::InternalError(format!(
                "Failed to prepare Git repository for skill {}: {}",
                skill.name, e
            ))
        })?;
    let repo_dir = state.skill_git.repo_path(&skill.name);

    let tag_name = format!("v{}", skill.version);
    let tag_msg = format!("v{}: Admin published", skill.version);
    let previous_tag_commit = state.skill_git.tag_commit(&repo_dir, &tag_name);

    // 已有 tag 保持不动（重复调用不移动历史 tag），仅在缺失时创建。
    if previous_tag_commit.is_none() {
        state
            .skill_git
            .git_tag_approved(&repo_dir, &tag_name, &tag_msg)
            .map_err(|e| ApiError::InternalError(format!("Failed to tag version: {}", e)))?;
    }

    // 统计文件数和总大小（从 git repo 统计）
    let (file_count, total_size_bytes) = state
        .registry
        .count_skill_files(&repo_dir)
        .unwrap_or((0, 0));

    // 复用审批的幂等写入：已有版本行只补 tag，避免重复 create 撞唯一键。
    use crate::db::repositories::version::{NewSkillVersion, VersionRepository};
    let version_repo = VersionRepository::new(state.agent_repo.pool().clone());
    if let Err(e) = version_repo
        .upsert_approved_version(NewSkillVersion {
            skill_name: skill.name.clone(),
            version: skill.version.clone(),
            git_commit_hash: None,
            git_tag: Some(tag_name.clone()),
            changelog: Some(tag_msg),
            file_count: file_count as i32,
            total_size_bytes: total_size_bytes as i64,
            uploaded_by: Some(admin_identity),
            git_remote_url: None,
        })
        .await
    {
        // 版本写入失败：把 tag 恢复到操作前，状态仍未改变。
        state
            .skill_git
            .restore_tag(&repo_dir, &tag_name, previous_tag_commit.as_deref());
        return Err(ApiError::InternalError(format!(
            "Failed to record version: {}",
            e
        )));
    }

    // tarball 生成失败即 fail-closed：在状态事务之前返回，上架状态保持不变。
    state
        .skill_git
        .generate_release_tarball(&skill.name, &skill.version)
        .map_err(|e| {
            ApiError::InternalError(format!(
                "Failed to generate release tarball for {} v{}: {}",
                skill.name, skill.version, e
            ))
        })?;

    // 单事务切换 status/marketplace_status/visibility/pre_marketplace_visibility
    // 并下线同名旧版本；0 行说明已被并发上架。
    let pre_visibility = skill.visibility.clone();
    let listed = skill_repo
        .admin_publish_skill(&skill_id, &skill.name, &pre_visibility)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to publish skill: {}", e)))?;
    if !listed {
        return Err(ApiError::Conflict(
            "Skill is already listed or was listed concurrently".to_string(),
        ));
    }

    reindex_skill(&state, &skill_id).await;

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some(skill.status.clone()),
            to_status: Some("published".to_string()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "admin_publish".to_string(),
            actor_id: agent_context.identity_id,
            reason: None,
        },
    )
    .await;

    // 上架已成功，审计失败只告警。
    if let Err(e) = state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(agent_context.subject),
                action: "skill_admin_published".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "previous_marketplace_status": skill.marketplace_status,
                    "new_marketplace_status": "listed",
                }),
            },
            tenant_id,
            organization_id,
        )
        .await
    {
        tracing::warn!(
            "Failed to write admin publish audit log for {}: {}",
            skill_id,
            e
        );
    }

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "message": format!("Skill {} listed on marketplace", skill.name),
            "skill_id": skill_id,
            "status": "published",
            "marketplace_status": "listed",
        })),
    ))
}

/// POST /api/v1/skills/:id/submit-to-marketplace - 提交已发布 Skill 到市场审核
pub async fn approve_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let AgentContext {
        subject,
        identity_id,
        ..
    } = agent_context;
    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;

    // RBAC 权限校验：需要 Approve 权限（自动校验不能审核自己的 Skill）
    check_skill_perm_db(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Approve,
    )
    .await?;

    if skill.status != "pending_review" {
        return Err(ApiError::BadRequest(
            "Skill must be in pending_review status to approve".to_string(),
        ));
    }

    let reviewer_id = identity_id;

    // 一致性顺序：先补齐本地仓库（REST/MCP 直接创建的 Skill 可能没有 .git），
    // 再 Git tag，然后 skill_versions，最后置 approved。
    // 任一步失败都回滚之前的副作用，避免状态已 approved 但 Git/版本记录缺失。
    state
        .skill_git
        .ensure_repo_with_content(&skill.name, &skill.content)
        .map_err(|e| {
            ApiError::InternalError(format!(
                "Failed to prepare Git repository for skill {}: {}",
                skill.name, e
            ))
        })?;
    let repo_dir = state.skill_git.repo_path(&skill.name);
    let tag_name = format!("v{}", skill.version);
    let tag_msg = format!("v{}: Approved version", skill.version);

    use crate::db::repositories::version::{NewSkillVersion, VersionRepository};
    let version_repo = VersionRepository::new(state.agent_repo.pool().clone());

    // 记录操作前状态：tag 旧指向 + 版本记录。失败时只回滚本次副作用。
    // 回退流程会先写入 git_tag = NULL 的版本行，这里不能假定版本不存在。
    let previous_tag_commit = state.skill_git.tag_commit(&repo_dir, &tag_name);
    let previous_version = version_repo
        .find_by_name_and_version(&skill.name, &skill.version)
        .await
        .map_err(|e| ApiError::InternalError(format!("Failed to inspect version record: {}", e)))?;

    state
        .skill_git
        .git_tag_approved(&repo_dir, &tag_name, &tag_msg)
        .map_err(|e| ApiError::InternalError(format!("Failed to tag version: {}", e)))?;

    // 统计文件数和总大小（从 git repo 统计）
    let (file_count, total_size_bytes) = state
        .registry
        .count_skill_files(&repo_dir)
        .unwrap_or((0, 0));

    // 版本记录幂等：已有行（如回退版本）只补 tag，不存在才创建
    let (_, version_created) = match version_repo
        .upsert_approved_version(NewSkillVersion {
            skill_name: skill.name.clone(),
            version: skill.version.clone(),
            git_commit_hash: None,
            git_tag: Some(tag_name.clone()),
            changelog: Some(tag_msg),
            file_count: file_count as i32,
            total_size_bytes: total_size_bytes as i64,
            uploaded_by: reviewer_id,
            git_remote_url: None,
        })
        .await
    {
        Ok(result) => result,
        Err(e) => {
            // 回滚 tag 到操作前状态，状态保持 pending_review
            state
                .skill_git
                .restore_tag(&repo_dir, &tag_name, previous_tag_commit.as_deref());
            return Err(ApiError::InternalError(format!(
                "Failed to record version: {}",
                e
            )));
        }
    };

    // 生成 tarball（尽力而为，缺少 tarball 不影响审批结果）
    let _ = state
        .skill_git
        .generate_release_tarball(&skill.name, &skill.version);

    // 最后置 approved：条件更新保证只有一个请求能完成状态迁移。
    match skill_repo
        .transition_status(&skill_id, "pending_review", "approved", reviewer_id, None)
        .await
    {
        Ok(true) => {}
        Ok(false) => {
            // 状态已被其他请求改变：tag/版本记录视为共享资源，不做清理。
            // 若已是 approved（并发重复审批），按幂等成功返回。
            let current_status = skill_repo
                .find_by_id(&skill_id)
                .await
                .ok()
                .flatten()
                .map(|s| s.status);
            if current_status.as_deref() == Some("approved") {
                return Ok((
                    StatusCode::OK,
                    Json(crate::api::models::SkillReviewResponse {
                        message: "Skill already approved".to_string(),
                        skill_id,
                    }),
                ));
            }
            return Err(ApiError::Conflict(
                "Skill status changed concurrently; approval aborted".to_string(),
            ));
        }
        Err(e) => {
            // 回滚：tag 恢复到旧状态；版本行按“本次新建 vs 已有”分别处理
            state
                .skill_git
                .restore_tag(&repo_dir, &tag_name, previous_tag_commit.as_deref());
            if version_created {
                if let Err(delete_err) = version_repo
                    .delete_by_name_and_version(&skill.name, &skill.version)
                    .await
                {
                    tracing::warn!(
                        "Failed to delete version record {}/{}: {}",
                        skill.name,
                        skill.version,
                        delete_err
                    );
                }
            } else if let Some(previous) = previous_version.as_ref() {
                if let Err(restore_err) = version_repo
                    .update_git_tag(&skill.name, &skill.version, previous.git_tag.as_deref())
                    .await
                {
                    tracing::warn!(
                        "Failed to restore version record {}/{}: {}",
                        skill.name,
                        skill.version,
                        restore_err
                    );
                }
            }
            return Err(ApiError::BadRequest(format!(
                "Failed to approve skill: {}",
                e
            )));
        }
    }

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some("pending_review".to_string()),
            to_status: Some("approved".to_string()),
            market_from: skill.marketplace_status.clone(),
            market_to: skill.marketplace_status.clone(),
            action: "skill_approved".to_string(),
            actor_id: identity_id,
            reason: None,
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(subject),
                action: "skill_reviewed".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({"action": "approved"}),
            },
            tenant_id,
            organization_id,
        )
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(crate::api::models::SkillReviewResponse {
            message: "Skill approved successfully".to_string(),
            skill_id,
        }),
    ))
}

pub async fn reject_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::RejectSkillBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let AgentContext {
        subject,
        identity_id,
        ..
    } = agent_context;
    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;

    // RBAC 权限校验：需要 Reject 权限（自动校验不能审核自己的 Skill）
    check_skill_perm_db(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Reject,
    )
    .await?;

    if skill.status != "pending_review" {
        return Err(ApiError::BadRequest(
            "Skill must be in pending_review status to reject".to_string(),
        ));
    }

    let reviewer_id = identity_id;

    skill_repo
        .update_status(&skill_id, "rejected", reviewer_id, body.reason.as_deref())
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to reject skill: {}", e)))?;

    // Git reset --soft HEAD~1 撤销审核中的 commit
    {
        let repo_dir = state.skill_git.repo_path(&skill.name);
        if repo_dir.join(".git").exists() {
            let _ = state.skill_git.git_reset_soft_head(&repo_dir);
        }
    }

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some("pending_review".to_string()),
            to_status: Some("rejected".to_string()),
            market_from: skill.marketplace_status.clone(),
            market_to: skill.marketplace_status.clone(),
            action: "skill_rejected".to_string(),
            actor_id: identity_id,
            reason: body.reason.clone(),
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(subject),
                action: "skill_reviewed".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({"action": "rejected", "reason": body.reason}),
            },
            tenant_id,
            organization_id,
        )
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(crate::api::models::SkillReviewResponse {
            message: "Skill rejected".to_string(),
            skill_id,
        }),
    ))
}
