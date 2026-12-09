//! 技能管理 handlers

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::helpers::{
    check_skill_perm, require_marketplace_admin, require_org_member, resolve_skill_tenant, ApiState,
};
use crate::api::error::ApiError;
use crate::api::jwt::{AgentContext, SCOPE_SKILLS_READ, SCOPE_SKILLS_WRITE};
use crate::models::{NewSkill, SkillUpdate};
use crate::services::LicenseService;

pub async fn list_skills_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    Query(query): Query<crate::api::models::ListSkillsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).min(100);

    let skills = state
        .registry
        .list_skills()
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    // 租户上下文：只保留 tenant_id 匹配的 Skill（含个人 Skill 与组织 Skill）
    let tenant_skill_ids: Option<std::collections::HashSet<String>> = match query.tenant_id {
        Some(tenant_id) => {
            let rows =
                sqlx::query_scalar::<_, String>("SELECT id FROM skills WHERE tenant_id = $1")
                    .bind(tenant_id)
                    .fetch_all(state.agent_repo.pool())
                    .await
                    .map_err(|e| ApiError::InternalError(e.to_string()))?;
            Some(rows.into_iter().collect())
        }
        None => None,
    };

    // 先按查询 scope 收窄（个人空间/组织/市场状态），再统一做读取可见性判定
    let scoped: Vec<_> = if let Some(org_id) = query.org_id {
        // Org member view: only skills owned by this org
        skills
            .into_iter()
            .filter(|s| s.owner_type == "organization" && s.owner_id == Some(org_id))
            .collect()
    } else if let Some(mkt_status) = &query.marketplace_status {
        // Marketplace admin view: filter by marketplace_status
        skills
            .into_iter()
            .filter(|s| {
                s.marketplace_status
                    .as_ref()
                    .map(|ms| ms == mkt_status)
                    .unwrap_or(false)
            })
            .collect()
    } else if query.scope_personal.unwrap_or(false) {
        // Personal scope view: 仅个人自己的 Skill
        skills
            .into_iter()
            .filter(|s| {
                s.owner_type == "user"
                    && identity_id.is_some()
                    && (s.owner_id == identity_id || s.author_identity_id == identity_id)
            })
            .collect()
    } else {
        skills
    };

    let scoped: Vec<_> = if let Some(ids) = tenant_skill_ids {
        scoped.into_iter().filter(|s| ids.contains(&s.id)).collect()
    } else {
        scoped
    };

    // 统一读取可见性：与 MCP/DETAIL 共用同一判定，过滤后再分页
    let mut filtered: Vec<_> = if let Some(id_id) = identity_id {
        let access = state
            .permission
            .build_skill_read_access(id_id)
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        let mut visible = Vec::with_capacity(scoped.len());
        for skill in scoped {
            let mut fields = crate::services::SkillReadFields::from(&skill);
            fields.tenant_id = state
                .skill_repo
                .get_tenant_id(&skill.id)
                .await
                .ok()
                .flatten();
            if state
                .permission
                .can_read_skill_with_access(&access, &fields)
                .await
            {
                visible.push(skill);
            }
        }
        visible
    } else {
        // 未登录仅可见已发布的市场 Skill
        scoped
            .into_iter()
            .filter(|s| {
                s.status == "published"
                    && matches!(
                        s.visibility,
                        crate::models::skill_policy::Visibility::Marketplace
                    )
            })
            .collect()
    };

    if let Some(ref tag) = query.tag {
        filtered.retain(|s| s.tags.iter().any(|t| t == tag));
    }

    if let Some(ref keyword) = query.keyword {
        let keyword_lower = keyword.to_lowercase();
        filtered.retain(|s| {
            s.name.to_lowercase().contains(&keyword_lower)
                || s.description.to_lowercase().contains(&keyword_lower)
        });
    }

    let total = filtered.len();
    let start = (page - 1) * page_size;
    let end = (start + page_size).min(total);

    let page_items: Vec<_> = if start < total {
        filtered[start..end].to_vec()
    } else {
        vec![]
    };

    let response = crate::api::models::ListResponse::new(page_items, total, page, page_size);
    Ok((StatusCode::OK, Json(response)))
}

pub async fn get_skill_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    Path(skill_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;

    // RBAC 权限校验：隐藏 Skill 统一按不存在处理，避免存在性侧信道。
    if check_skill_perm(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Read,
    )
    .await
    .is_err()
    {
        return Err(ApiError::NotFound(format!("Skill {} not found", skill_id)));
    }

    let stats = state.evaluator.get_stats(&skill_id).await.ok();

    let detail = crate::models::SkillDetail {
        metadata: (&skill).into(),
        content: skill.content,
        stats,
    };
    Ok((StatusCode::OK, Json(detail)))
}

pub async fn create_skill_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::CreateSkillBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;

    let subject = agent_context.subject.clone();
    let agent_org_id = agent_context.org_id;
    let identity_id = agent_context
        .identity_id
        .ok_or_else(|| ApiError::Unauthorized("identity_id required".to_string()))?;

    // owner_type: body 显式指定 > 自动推断（agent_org_id 存在 → organization，否则 user）
    let effective_owner_type = body.owner_type.as_deref().unwrap_or_else(|| {
        if agent_org_id.is_some() {
            "organization"
        } else {
            "user"
        }
    });

    let (owner_type, owner_id, default_visibility) = if effective_owner_type == "organization" {
        // organization_id: body 显式指定 > 调用者关联的组织
        let org_id = body.organization_id.or(agent_org_id).ok_or_else(|| {
            ApiError::BadRequest(
                "organization_id is required when owner_type is organization".to_string(),
            )
        })?;

        // 组织 Skill 创建要求调用者属于该组织（super_admin / 该租户 tenant_admin 自动通过）
        require_org_member(&state, &agent_context, org_id, None).await?;

        (
            "organization".to_string(),
            Some(org_id),
            crate::models::skill_policy::Visibility::OrgVisible,
        )
    } else {
        // 个人用户创建 Skill 时，自动设置为本人所有
        (
            "user".to_string(),
            Some(identity_id),
            crate::models::skill_policy::Visibility::Private,
        )
    };

    // 用户显式指定的 visibility 优先，否则使用按 owner_type 的默认值
    let visibility = match body.visibility.as_deref() {
        Some("private") => crate::models::skill_policy::Visibility::Private,
        Some("group_visible") => crate::models::skill_policy::Visibility::GroupVisible,
        Some("org_visible") => crate::models::skill_policy::Visibility::OrgVisible,
        Some("tenant_visible") => crate::models::skill_policy::Visibility::TenantVisible,
        Some("marketplace") => crate::models::skill_policy::Visibility::Marketplace,
        Some("shared") => crate::models::skill_policy::Visibility::Shared,
        Some(other) => {
            return Err(ApiError::BadRequest(format!(
                "Invalid visibility '{}'; expected private, group_visible, org_visible, tenant_visible, marketplace, or shared",
                other
            )))
        }
        None => default_visibility,
    };

    // 显式指定的租户优先（多租户账号必须指定，否则由 Key 绑定/唯一租户推断）
    let tenant_id_hint = body.tenant_id;
    let tenant_id = resolve_skill_tenant(
        &state,
        identity_id,
        agent_context.tenant_id,
        tenant_id_hint,
        &owner_type,
        owner_id,
    )
    .await?;
    let new_skill = NewSkill {
        tenant_id,
        name: body.name,
        description: body.description,
        tags: body.tags,
        content: body.content,
        version: body.version.unwrap_or_else(|| "1.0.0".to_string()),
        git_url: body.git_url.clone(),
        visibility: Some(visibility),
        tools: body.tools.clone(),
        owner_type,
        owner_id,
        author_identity_id: Some(identity_id),
    };

    // 检查 License 技能配额（仅当配置了 License 文件时生效）
    let license = LicenseService::new();
    if license.is_configured() {
        let current = state
            .skill_repo
            .count()
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        license.can_create_skill(current)?;
    }

    let skill = state
        .registry
        .create_skill(new_skill, &subject, &state.search)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to create skill: {}", e)))?;

    let response = crate::api::models::SkillCreatedResponse {
        message: "Skill created successfully".to_string(),
        skill_id: skill.id,
    };
    Ok((StatusCode::CREATED, Json(response)))
}

pub async fn update_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context: AgentContext,
    Json(body): Json<crate::api::models::UpdateSkillBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;

    let is_market_admin = require_marketplace_admin(&state, &agent_context)
        .await
        .is_ok();

    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;

    let identity_id = agent_context.require_identity()?;
    let subject = agent_context.subject.clone();

    if !is_market_admin {
        check_skill_perm(
            &state,
            Some(identity_id),
            &skill,
            crate::services::SkillAction::Update,
        )
        .await?;
    }

    // 如果当前是市场已上架状态，编辑内容需要走审核流程
    if skill.marketplace_status.as_deref() == Some("listed")
        || skill.marketplace_status.as_deref() == Some("pending_update")
    {
        use crate::db::repositories::skill::SkillRepository;
        let pool = state.agent_repo.pool().clone();
        let skill_repo = SkillRepository::new(pool);

        // 鏋勫缓 draft_content
        let mut draft = serde_json::Map::new();
        if let Some(ref desc) = body.description {
            draft.insert(
                "description".to_string(),
                serde_json::Value::String(desc.clone()),
            );
        }
        if let Some(ref tags) = body.tags {
            draft.insert("tags".to_string(), serde_json::json!(tags));
        }
        if let Some(ref content) = body.content {
            draft.insert(
                "content".to_string(),
                serde_json::Value::String(content.clone()),
            );
        }

        // 条件迁移: listed/pending_update -> pending_update，draft 与状态同一条 SQL 原子写入
        let begun = skill_repo
            .begin_marketplace_update(&skill_id, &serde_json::Value::Object(draft))
            .await
            .map_err(|e| ApiError::BadRequest(format!("Failed to save draft: {}", e)))?;
        if !begun {
            return Err(ApiError::Conflict(
                "Skill is no longer listed or pending update review".to_string(),
            ));
        }

        state
            .audit_repo
            .create(crate::db::repositories::audit::NewAuditLog {
                agent_id: Some(subject),
                action: "marketplace_update_submitted".to_string(),
                resource_type: "skill".to_string(),
                resource_id: Some(skill_id.clone()),
                details: serde_json::json!({
                    "skill_name": skill.name,
                    "marketplace_status": "pending_update",
                }),
            })
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;

        return Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "message": "Update submitted for review",
                "skill_id": skill_id,
                "marketplace_status": "pending_update",
            })),
        ));
    }

    // 非市场 Skill：直接更新
    let visibility = body.visibility.as_ref().map(|v| match v.as_str() {
        "private" => crate::models::skill_policy::Visibility::Private,
        "group_visible" => crate::models::skill_policy::Visibility::GroupVisible,
        "org_visible" => crate::models::skill_policy::Visibility::OrgVisible,
        "tenant_visible" => crate::models::skill_policy::Visibility::TenantVisible,
        "marketplace" => crate::models::skill_policy::Visibility::Marketplace,
        "shared" => crate::models::skill_policy::Visibility::Shared,
        _ => crate::models::skill_policy::Visibility::OrgVisible,
    });

    let update = SkillUpdate {
        description: body.description,
        tags: body.tags,
        content: body.content,
        git_url: body.git_url.clone(),
        visibility,
        tools: body.tools.clone(),
    };

    state
        .registry
        .update_skill(&skill_id, update, &subject, &state.search)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to update skill: {}", e)))?;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "message": "Skill updated successfully",
        })),
    ))
}

pub async fn delete_skill_handler(
    State(state): State<ApiState>,
    Path(skill_id): Path<String>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    // 权限校验：只有所有者和管理员可以删除
    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;
    check_skill_perm(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Delete,
    )
    .await?;

    // 市场 Skill 在上架中或等待下架审核期间不允许删除
    if skill.marketplace_status.as_deref() == Some("listed")
        || skill.marketplace_status.as_deref() == Some("pending_delist")
    {
        return Err(ApiError::BadRequest(
            "Cannot delete this marketplace skill. Please delist it first.".to_string(),
        ));
    }

    state
        .registry
        .delete_skill(&skill_id, &state.search)
        .await
        .map_err(|e| ApiError::BadRequest(format!("Failed to delete skill: {}", e)))?;

    // 同时删除 Git 仓库目录
    let repo_dir = state.skill_git.repo_path(&skill.name);
    if repo_dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&repo_dir) {
            tracing::warn!("Failed to delete git repo {}: {}", repo_dir.display(), e);
        } else {
            tracing::info!("Deleted git repo for skill {}", skill.name);
        }
    }

    // 同时删除 release tarball
    let release_path = state.skill_git.releases_dir().join(&skill.name);
    if release_path.exists() {
        let _ = std::fs::remove_dir_all(&release_path);
    }

    let response = crate::api::models::MessageResponse {
        message: "Skill deleted successfully".to_string(),
    };
    Ok((StatusCode::OK, Json(response)))
}

pub async fn get_skill_stats_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    Path(skill_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|_| ApiError::NotFound(format!("Skill {} not found", skill_id)))?;
    if check_skill_perm(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Read,
    )
    .await
    .is_err()
    {
        return Err(ApiError::NotFound(format!("Skill {} not found", skill_id)));
    }

    // 获取统计；如果没有评价数据则返回默认值
    let stats = state
        .evaluator
        .get_stats(&skill_id)
        .await
        .unwrap_or_else(|_| crate::models::evaluation::SkillStats {
            skill_id: skill_id.clone(),
            success_rate: 0.0,
            avg_duration_ms: 0,
            total_evaluations: 0,
            unique_agents: 0,
            confidence: 0.0,
            rating: None,
            rating_count: 0,
            tags: vec![],
            local_version: None,
            latest_version: "1.0.0".to_string(),
            upgrade_available: false,
        });

    Ok((StatusCode::OK, Json(stats)))
}

/// GET /api/v1/skills/:id/files - 列出 Skill 包中的所有文件
pub async fn list_skill_files_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    Path(skill_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;

    if check_skill_perm(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Read,
    )
    .await
    .is_err()
    {
        return Err(ApiError::NotFound(format!("Skill {} not found", skill_id)));
    }

    let files = state
        .skill_git
        .list_files_at_version(&skill.name, &skill.version)
        .unwrap_or_default();

    Ok((StatusCode::OK, Json(serde_json::json!({ "files": files }))))
}

/// GET /api/v1/skills/:id/files/*path — 获取 Skill 包中某个文件的内容
pub async fn get_skill_file_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    axum::extract::Path((skill_id, file_path)): axum::extract::Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;

    if check_skill_perm(
        &state,
        identity_id,
        &skill,
        crate::services::SkillAction::Read,
    )
    .await
    .is_err()
    {
        return Err(ApiError::NotFound(format!("Skill {} not found", skill_id)));
    }

    let raw = state
        .skill_git
        .get_file_at_version(&skill.name, &skill.version, &file_path)
        .map_err(|e| ApiError::NotFound(format!("File '{}' not found: {}", file_path, e)))?;

    // 检测是否为二进制文件。
    //
    // 不能按「非 ASCII 可打印字节数」判断：UTF-8 中文每字 3 字节且字节值都 >= 0x80，
    // 一个中文 Markdown 在前 1024 字节内就会超标，被误报成 binary。
    // 正确做法是看原内容能否按 UTF-8 解码，并对已知文本扩展名直接放行。
    let is_binary = is_binary_content(&raw, &file_path);

    let content = if is_binary {
        let ext = std::path::Path::new(&file_path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        let size = raw.len();
        format!("[Binary file: {} bytes, type: .{ext}]", size)
    } else {
        raw
    };

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "path": file_path,
            "content": content,
            "binary": is_binary,
        })),
    ))
}

/// 判断文件内容是否应被视为二进制（不可当文本展示）。
///
/// `raw` 通常来自 `String::from_utf8_lossy` 或直接读取的 UTF-8 文本，因此这里：
/// 1. 含 NUL 字节 → 二进制
/// 2. 已知文本扩展名 → 文本（避免中文内容被误判）
/// 3. 其余情况看 UTF-8 替换字符（U+FFFD）占比，超过 5% 视为二进制
fn is_binary_content(raw: &str, file_path: &str) -> bool {
    if raw.as_bytes().contains(&0) {
        return true;
    }

    let ext = std::path::Path::new(file_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    const TEXT_EXT: &[&str] = &[
        "md",
        "markdown",
        "mdx",
        "txt",
        "json",
        "jsonl",
        "yaml",
        "yml",
        "toml",
        "rs",
        "py",
        "js",
        "mjs",
        "cjs",
        "ts",
        "jsx",
        "tsx",
        "sh",
        "bash",
        "zsh",
        "ps1",
        "bat",
        "csv",
        "tsv",
        "xml",
        "html",
        "htm",
        "css",
        "scss",
        "less",
        "sql",
        "ini",
        "cfg",
        "conf",
        "env",
        "gitignore",
        "dockerfile",
        "lock",
        "proto",
        "graphql",
        "vue",
        "svelte",
    ];
    if TEXT_EXT.contains(&ext.as_str()) {
        return false;
    }

    let total = raw.chars().count().max(1);
    let replacement = raw.chars().filter(|c| *c == '\u{FFFD}').count();
    replacement * 100 / total > 5
}
