//! 市场管理 handlers

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::helpers::{
    check_skill_perm_db, record_transition, reindex_skill, require_marketplace_admin,
    require_marketplace_admin_for_skill, require_marketplace_admin_only, require_super_admin,
    resolve_skill_scope, ApiState,
};
use crate::api::error::ApiError;
use crate::api::jwt::{AgentContext, SCOPE_SKILLS_READ, SCOPE_SKILLS_WRITE};

pub async fn submit_to_marketplace_handler(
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

    // RBAC 权限校验：需要 PublishToMarketplace 权限
    check_skill_perm_db(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::PublishToMarketplace,
    )
    .await?;

    // 必须是已发布状态
    if skill.status != "published" {
        return Err(ApiError::BadRequest(
            "Only published skills can be submitted to marketplace".to_string(),
        ));
    }

    // 条件迁移：同时保存提交前的 visibility 并置为 pending_review。
    // 0 行表示状态已被并发修改（待审核/已上架等），映射为 409。
    let submitted = skill_repo
        .submit_to_marketplace(&skill_id, Some(&skill.visibility))
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to submit to marketplace: {}", e)))?;
    if !submitted {
        return Err(ApiError::Conflict(
            "Skill is already pending marketplace review or listed".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("pending_review".to_string()),
            action: "submit_to_marketplace".to_string(),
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
                action: "skill_submitted_to_marketplace".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "previous_visibility": skill.visibility,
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
            "message": "Skill submitted to marketplace review".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "pending_review",
        })),
    ))
}

/// POST /api/v1/admin/marketplace/:id/approve - 市场审核通过
pub async fn marketplace_review_approve_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, true).await?;

    // 条件迁移: pending_review -> listed，同一条 SQL 设置 visibility=marketplace
    let approved = skill_repo
        .approve_marketplace(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to approve: {}", e)))?;
    if !approved {
        return Err(ApiError::Conflict(
            "Skill is not pending marketplace review".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "marketplace_review_approved".to_string(),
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
                action: "marketplace_review_approved".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "listed",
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
            "message": "Marketplace review approved".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "listed",
        })),
    ))
}

/// POST /api/v1/admin/marketplace/:id/reject - 市场审核驳回
pub async fn marketplace_review_reject_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, true).await?;

    // 条件迁移: pending_review -> rejected，同一条 SQL 从 pre_marketplace_visibility 恢复可见性
    let rejected = skill_repo
        .reject_marketplace(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to reject: {}", e)))?;
    if !rejected {
        return Err(ApiError::Conflict(
            "Skill is not pending marketplace review".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("rejected".to_string()),
            action: "marketplace_review_rejected".to_string(),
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
                action: "marketplace_review_rejected".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "rejected",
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
            "message": "Marketplace review rejected".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "rejected",
        })),
    ))
}

/// POST /api/v1/admin/marketplace/:id/relist - 重新上架已下架的 Skill
pub async fn marketplace_relist_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    // 破例通道：直接改上下架状态会绕过审批，仅限平台超级管理员
    require_super_admin(&state, &agent_context).await?;

    // 条件迁移: delisted/unlisted -> listed，同一条 SQL 设置 visibility=marketplace
    let relisted = skill_repo
        .relist_marketplace(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to relist: {}", e)))?;
    if !relisted {
        return Err(ApiError::Conflict(
            "Only delisted or unlisted skills can be relisted".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "marketplace_relist".to_string(),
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
                action: "marketplace_skill_relisted".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "listed",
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
            "message": "Skill relisted on marketplace".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "listed",
        })),
    ))
}

pub async fn marketplace_delist_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    // marketplace_admin and marketplace_reviewer can both delist
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    // 破例通道：直接改上下架状态会绕过审批，仅限平台超级管理员
    require_super_admin(&state, &agent_context).await?;

    let pre_visibility = skill
        .pre_marketplace_visibility
        .as_deref()
        .unwrap_or("private");

    // 条件迁移: listed -> delisted，同一条 SQL 从 pre_marketplace_visibility 恢复可见性
    let delisted = skill_repo
        .delist_marketplace(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to delist: {}", e)))?;
    if !delisted {
        return Err(ApiError::Conflict(
            "Only currently listed skills can be delisted".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("delisted".to_string()),
            action: "marketplace_delist".to_string(),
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
                action: "marketplace_skill_delisted".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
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
            "message": "Skill delisted from marketplace".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "delisted",
        })),
    ))
}

pub async fn marketplace_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { subject: _, .. }: AgentContext,
    Query(query): Query<crate::api::models::MarketplaceQuery>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    // 市场不再只列「已上架」：展示调用者在其权限范围内可访问的全部已发布技能，
    // 并用 scope 标注归属范围（marketplace / tenant / organization / team / private）。
    let mut skills: Vec<crate::db::repositories::skill::Skill> = skill_repo
        .list_all()
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
        .into_iter()
        .filter(|s| s.status == "published")
        .collect();
    skills.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    // 市场与 Agent/MCP 使用同一读取判定。上架 Skill 的 visibility=marketplace，
    // 因此对所有已认证用户共享；未来如出现受限上架也自动遵循同一逻辑。
    if let Some(identity_id) = agent_context.identity_id {
        let access = state
            .permission
            .build_skill_read_access(identity_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;

        // list_all 不带 tenant_id，但读取判定（尤其 tenant_visible / 租户管理员越权）
        // 必须知道技能所属租户，否则同租户普通成员会被误判为无权访问。
        let tenant_map: std::collections::HashMap<String, Option<uuid::Uuid>> =
            sqlx::query_as::<_, (String, Option<uuid::Uuid>)>("SELECT id, tenant_id FROM skills")
                .fetch_all(state.agent_repo.pool())
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?
                .into_iter()
                .collect();

        let mut visible = Vec::with_capacity(skills.len());
        for skill in skills {
            let fields = crate::services::SkillReadFields {
                id: &skill.id,
                owner_type: &skill.owner_type,
                owner_id: skill.owner_id,
                tenant_id: tenant_map.get(&skill.id).copied().flatten(),
                author_identity_id: skill.author_identity_id,
                status: &skill.status,
                visibility: &skill.visibility,
                marketplace_status: skill.marketplace_status.as_deref(),
            };
            if state
                .permission
                .can_read_skill_with_access(&access, &fields)
                .await
            {
                visible.push(skill);
            }
        }
        skills = visible;
    }

    // 分页与 total 都基于「可访问集合」

    // 评分聚合（1–5 星）：用于展示与排序
    let ratings = state
        .evaluator
        .ratings_by_skill()
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    // 按范围过滤（scope=marketplace/tenant/organization/team/private）
    if let Some(wanted) = query
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        skills.retain(|s| skill_scope(s) == wanted);
    }

    // 排序：下载量 / 评分 / 最新
    match query.sort.as_deref().unwrap_or("newest") {
        "installs" => skills.sort_by(|a, b| b.install_count.cmp(&a.install_count)),
        "rating" => skills.sort_by(|a, b| {
            let ra = ratings.get(&a.id).map(|(avg, _)| *avg).unwrap_or(-1.0);
            let rb = ratings.get(&b.id).map(|(avg, _)| *avg).unwrap_or(-1.0);
            rb.partial_cmp(&ra).unwrap_or(std::cmp::Ordering::Equal)
        }),
        _ => skills.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
    }

    // total 基于「可访问 + 范围过滤后」的集合
    let total_accessible = skills.len() as i64;

    // 先批量取作者名（list_all 不带，市场卡片要展示）
    let mut author_names: std::collections::HashMap<uuid::Uuid, String> =
        std::collections::HashMap::new();
    for skill in &skills {
        if let Some(author_id) = skill.author_identity_id {
            if author_names.contains_key(&author_id) {
                continue;
            }
            if let Ok(Some(identity)) = state.identity.get(author_id).await {
                author_names.insert(
                    author_id,
                    identity
                        .display_name
                        .clone()
                        .unwrap_or_else(|| identity.name.clone()),
                );
            }
        }
    }

    // 分页 + 标注范围
    let scoped: Vec<serde_json::Value> = skills
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .map(|skill| {
            let scope = skill_scope(&skill);
            let mut value = serde_json::to_value(&skill).unwrap_or(serde_json::json!({}));
            if let Some(obj) = value.as_object_mut() {
                obj.insert("scope".to_string(), serde_json::json!(scope));
                if let Some((avg, count)) = ratings.get(&skill.id) {
                    obj.insert(
                        "rating".to_string(),
                        serde_json::json!((*avg * 10.0).round() / 10.0),
                    );
                    obj.insert("rating_count".to_string(), serde_json::json!(count));
                }
                if let Some(author_id) = skill.author_identity_id {
                    if let Some(name) = author_names.get(&author_id) {
                        obj.insert("author_name".to_string(), serde_json::json!(name));
                    }
                }
            }
            value
        })
        .collect();

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "data": scoped, "total": total_accessible })),
    ))
}

/// GET /api/v1/skills/:name/download/:version?token=...
/// 返回 skill 目录的 tar.gz 包
/// token 为 DB 中的不透明 UUID，由 skills.install 生成，10 分钟有效
// ============================================================================
// Marketplace Delist Request Workflow (Author → Admin/Reviewer)
// ============================================================================

/// POST /api/v1/skills/:id/request-delist - 作者申请下架市场上架的 Skill
pub async fn request_marketplace_delist_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::RequestDelistBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let identity_id = agent_context.require_identity()?;

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;

    // 只有 Skill 的作者（owner）或组织 Admin 可以申请下架
    let mut is_owner = false;

    if skill.owner_type == "user" {
        // 个人 Skill：作者本人可申请下架
        is_owner =
            skill.owner_id == Some(identity_id) || skill.author_identity_id == Some(identity_id);
    } else if skill.owner_type == "organization" {
        // 组织 Skill：组织 Admin 及以上可申请下架
        if let Some(org_id) = skill.owner_id {
            match state.permission.get_org_role(identity_id, org_id).await {
                Ok(Some(role)) if role >= crate::models::org_membership::OrgRole::Admin => {
                    is_owner = true;
                }
                _ => {}
            }
        }
    }

    // 市场管理员 / 技能所属租户的管理员也可以发起下架申请（仍需审核通过才生效）
    if !is_owner {
        let is_market_admin = state
            .permission
            .has_any_system_role(identity_id, &["super_admin", "marketplace_admin"])
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if is_market_admin {
            is_owner = true;
        } else if let Some(Some(tenant_id)) = sqlx::query_scalar::<_, Option<uuid::Uuid>>(
            "SELECT tenant_id FROM skills WHERE id = $1",
        )
        .bind(&skill_id)
        .fetch_optional(state.agent_repo.pool())
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
        {
            let tenant_admin_ids = state
                .permission
                .get_tenant_admin_tenant_ids(identity_id)
                .await
                .map_err(|e| ApiError::InternalError(e.to_string()))?;
            if tenant_admin_ids.contains(&tenant_id) {
                is_owner = true;
            }
        }
    }

    if !is_owner {
        return Err(ApiError::Unauthorized(
            "Only the skill owner, a marketplace admin, or the skill's tenant admin can request delisting".to_string(),
        ));
    }

    // 条件迁移: listed -> pending_delist，原因与状态同一条 SQL 写入 review_comment
    let requested = skill_repo
        .request_marketplace_delist(&skill_id, body.reason.as_deref())
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to request delist: {}", e)))?;
    if !requested {
        return Err(ApiError::Conflict(
            "Only listed marketplace skills can request delisting".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("pending_delist".to_string()),
            action: "marketplace_delist_requested".to_string(),
            actor_id: Some(identity_id),
            reason: body.reason.clone(),
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(agent_context.subject),
                action: "marketplace_delist_requested".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "reason": body.reason,
                    "new_marketplace_status": "pending_delist",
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
            "message": "Delist request submitted for review".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "pending_delist",
        })),
    ))
}

/// POST /api/v1/admin/marketplace/:id/approve-delist - 市场管理员批准下架请求
pub async fn marketplace_approve_delist_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, true).await?;

    let pre_visibility = skill
        .pre_marketplace_visibility
        .as_deref()
        .unwrap_or("private");

    // 条件迁移: pending_delist -> delisted，同一条 SQL 从 pre_marketplace_visibility 恢复可见性
    let delisted = skill_repo
        .approve_marketplace_delist(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to approve delist: {}", e)))?;
    if !delisted {
        return Err(ApiError::Conflict(
            "Skill is not pending delist review".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("delisted".to_string()),
            action: "marketplace_delist_approved".to_string(),
            actor_id: agent_context.identity_id,
            reason: skill.marketplace_delist_reason.clone(),
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(agent_context.subject),
                action: "marketplace_delist_approved".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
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
            "message": "Delist request approved, skill delisted from marketplace".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "delisted",
        })),
    ))
}

/// POST /api/v1/admin/marketplace/:id/reject-delist - 市场管理员驳回下架申请
pub async fn marketplace_reject_delist_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, true).await?;

    // 条件迁移: pending_delist -> listed
    let rejected = skill_repo
        .reject_marketplace_delist(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to reject delist: {}", e)))?;
    if !rejected {
        return Err(ApiError::Conflict(
            "Skill is not pending delist review".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "marketplace_delist_rejected".to_string(),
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
                action: "marketplace_delist_rejected".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "listed",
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
            "message": "Delist request rejected, skill remains listed".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "listed",
        })),
    ))
}

// ============================================================================
// Marketplace Update Review Workflow (pending_update)
// ============================================================================

/// POST /api/v1/admin/marketplace/:id/approve-update - 批准内容更新
pub async fn marketplace_approve_update_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, true).await?;

    // 事务迁移: 锁定 pending_update 行，应用 description/tags 草稿并置回 listed、清空草稿
    let approved = skill_repo
        .approve_marketplace_update(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to apply update: {}", e)))?;
    if !approved {
        return Err(ApiError::Conflict(
            "Skill is not pending update review".to_string(),
        ));
    }

    // 更新搜索索引
    reindex_skill(&state, &skill_id).await;

    let (tenant_id, organization_id) =
        resolve_skill_scope(&state, &skill.owner_type, skill.owner_id).await;
    record_transition(
        &state,
        crate::db::repositories::skill::NewStateTransition {
            skill_id: skill_id.clone(),
            from_status: Some(skill.status.clone()),
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "marketplace_update_approved".to_string(),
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
                action: "marketplace_update_approved".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "listed",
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
            "message": "Update approved and applied".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "listed",
        })),
    ))
}

/// POST /api/v1/admin/marketplace/:id/reject-update - 驳回内容更新
pub async fn marketplace_reject_update_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let _ = agent_context.require_identity()?;

    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    require_marketplace_admin_for_skill(&state, &agent_context, &skill_id, true).await?;

    // 条件迁移: pending_update -> listed，同一条 SQL 清空 draft
    let discarded = skill_repo
        .discard_marketplace_update(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to clear draft: {}", e)))?;
    if !discarded {
        return Err(ApiError::Conflict(
            "Skill is not pending update review".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "marketplace_update_rejected".to_string(),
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
                action: "marketplace_update_rejected".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "listed",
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
            "message": "Update rejected, skill remains listed".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "listed",
        })),
    ))
}

/// POST /api/v1/skills/:id/cancel-update - 作者取消更新草稿
pub async fn cancel_update_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    use crate::db::repositories::skill::SkillRepository;
    let pool = state.agent_repo.pool().clone();
    let skill_repo = SkillRepository::new(pool);

    let identity_id = agent_context.require_identity()?;

    let skill = skill_repo
        .find_by_id(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?
        .ok_or_else(|| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;

    // RBAC 权限校验：需要 Update 权限（个人所有者或组织 Admin+/Developer own scope）
    check_skill_perm_db(
        &state,
        Some(identity_id),
        &skill,
        crate::services::SkillAction::Update,
    )
    .await?;

    // 条件迁移: pending_update -> listed，同一条 SQL 清空 draft
    let discarded = skill_repo
        .discard_marketplace_update(&skill_id)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to clear draft: {}", e)))?;
    if !discarded {
        return Err(ApiError::Conflict(
            "Skill is not pending update review".to_string(),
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
            to_status: Some(skill.status.clone()),
            market_from: skill.marketplace_status.clone(),
            market_to: Some("listed".to_string()),
            action: "marketplace_update_cancelled".to_string(),
            actor_id: Some(identity_id),
            reason: None,
        },
    )
    .await;

    state
        .audit_repo
        .create_scoped(
            crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(agent_context.subject),
                action: "marketplace_update_cancelled".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "new_marketplace_status": "listed",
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
            "message": "Update cancelled, skill remains listed".to_string(),
            "skill_id": skill_id,
            "marketplace_status": "listed",
        })),
    ))
}

/// GET /api/v1/admin/marketplace/stats - 市场统计（市场管理员/审核员可访问）
pub async fn marketplace_stats_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Query(query): Query<crate::api::models::TenantScopeQuery>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;

    // 市场统计：系统级市场角色，或所查租户的租户管理员（租户 owner 在本租户内拥有最大权限）
    let stats_identity = agent_context.require_identity()?;
    let global_admin = state
        .permission
        .has_any_system_role(
            stats_identity,
            &["super_admin", "marketplace_admin", "marketplace_reviewer"],
        )
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if !global_admin {
        let scoped_tenant = query.tenant_id.ok_or_else(|| {
            ApiError::Forbidden(
                "Marketplace admin access required (global admin, or tenant admin with tenant_id)"
                    .to_string(),
            )
        })?;
        let tenant_admin_ids = state
            .permission
            .get_tenant_admin_tenant_ids(stats_identity)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        if !tenant_admin_ids.contains(&scoped_tenant) {
            return Err(ApiError::Forbidden(
                "Marketplace admin access required for this tenant".to_string(),
            ));
        }
    }

    let pool = state.agent_repo.pool();
    let tenant_id = query.tenant_id;

    // 可选租户过滤：只统计该租户下组织拥有的 Skill。
    let scope = r#"($1::uuid IS NULL OR (owner_type = 'organization' AND owner_id IN (SELECT id FROM organizations WHERE tenant_id = $1)))"#;

    let metrics = sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64)>(&format!(
        r#"SELECT
            COUNT(*) FILTER (WHERE marketplace_status = 'listed'),
            COUNT(*) FILTER (WHERE marketplace_status = 'pending_review'),
            COUNT(*) FILTER (WHERE marketplace_status = 'pending_update'),
            COUNT(*) FILTER (WHERE marketplace_status = 'pending_delist'),
            COUNT(*) FILTER (WHERE marketplace_status = 'listed' AND created_at >= date_trunc('month', NOW())),
            COALESCE(SUM(install_count) FILTER (WHERE marketplace_status = 'listed'), 0)
        FROM skills WHERE {}"#,
        scope
    ))
    .bind(tenant_id)
    .fetch_one(pool)
    .await
    .unwrap_or((0, 0, 0, 0, 0, 0));

    let (listed, pending_review, pending_update, pending_delist, new_this_month, total_installs) =
        metrics;

    // 按 marketplace_status 计数（NULL 归一为 "none"）
    let status_rows = sqlx::query_as::<_, (String, i64)>(&format!(
        r#"SELECT COALESCE(marketplace_status, 'none') AS status, COUNT(*)
           FROM skills WHERE {} GROUP BY 1 ORDER BY 1"#,
        scope
    ))
    .bind(tenant_id)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let mut status_counts = serde_json::Map::new();
    for (status, count) in status_rows {
        status_counts.insert(status, serde_json::json!(count));
    }

    // 近 7 天状态迁移数
    let transitions_last_7d = sqlx::query_scalar::<_, i64>(&format!(
        r#"SELECT COUNT(*)
           FROM skill_state_transitions t
           JOIN skills s ON s.id = t.skill_id
           WHERE t.created_at >= NOW() - INTERVAL '7 days' AND {}"#,
        scope
    ))
    .bind(tenant_id)
    .fetch_one(pool)
    .await
    .unwrap_or(0);

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "listed": listed,
            "pending_review": pending_review,
            "pending_update": pending_update,
            "pending_delist": pending_delist,
            "new_this_month": new_this_month,
            "total_installs": total_installs,
            "status_counts": status_counts,
            "transitions_last_7d": transitions_last_7d,
        })),
    ))
}

/// GET /api/v1/admin/skills/:id/transitions - Skill 状态迁移历史
///
/// 权限：super_admin / marketplace_admin（与市场管理后台一致）。
pub async fn list_skill_transitions_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
    Query(query): Query<crate::api::models::ListTransitionsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    require_marketplace_admin_only(&state, &agent_context).await?;

    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|_| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    if skill.marketplace_status.is_none() {
        let identity_id = agent_context.require_identity()?;
        let is_super = state
            .permission
            .is_super_admin(identity_id)
            .await
            .unwrap_or(false);
        if !is_super {
            return Err(ApiError::Forbidden(
                "Transitions are only available for marketplace skills".to_string(),
            ));
        }
    }

    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);

    let transitions = state
        .skill_repo
        .list_transitions(&skill_id, limit, offset)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    Ok((StatusCode::OK, Json(transitions)))
}

/// 技能的归属范围（用于市场过滤与标签）。
fn skill_scope(skill: &crate::db::repositories::skill::Skill) -> &'static str {
    if skill.marketplace_status.as_deref() == Some("listed") {
        "marketplace"
    } else {
        match skill.visibility.as_str() {
            "tenant_visible" => "tenant",
            "org_visible" => "organization",
            "group_visible" => "team",
            _ => "private",
        }
    }
}
