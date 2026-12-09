//! 技能上传与版本管理 handlers

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::helpers::{
    require_admin, require_org_member, require_skill_read_by_name, resolve_skill_tenant, ApiState,
};
use crate::api::error::ApiError;
use crate::api::jwt::{AgentContext, SCOPE_SKILLS_READ, SCOPE_SKILLS_WRITE};
use crate::services::LicenseService;

pub async fn upload_skill_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    mut multipart: axum::extract::Multipart,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let subject = agent_context.subject.clone();

    let mut zip_data: Option<Vec<u8>> = None;
    let mut owner_type = "user".to_string();
    let mut owner_id: Option<uuid::Uuid> = None;
    let mut tenant_id_hint: Option<uuid::Uuid> = None;
    let mut author_identity_id: Option<uuid::Uuid> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                let data = field
                    .bytes()
                    .await
                    .map_err(|e| ApiError::BadRequest(format!("Failed to read file: {}", e)))?;
                zip_data = Some(data.to_vec());
            }
            "owner_type" => {
                owner_type = field.text().await.unwrap_or_else(|_| "user".to_string());
            }
            "owner_id" => {
                let val = field.text().await.unwrap_or_default();
                if !val.is_empty() {
                    owner_id = uuid::Uuid::parse_str(&val).ok();
                }
            }
            "tenant_id" => {
                let val = field.text().await.unwrap_or_default();
                if !val.is_empty() {
                    tenant_id_hint = uuid::Uuid::parse_str(&val).ok();
                }
            }
            "author_identity_id" => {
                let val = field.text().await.unwrap_or_default();
                if !val.is_empty() {
                    author_identity_id = uuid::Uuid::parse_str(&val).ok();
                }
            }
            _ => {}
        }
    }

    let zip_data = zip_data
        .ok_or_else(|| ApiError::BadRequest("ZIP file is required in 'file' field".to_string()))?;
    let identity_id = agent_context
        .identity_id
        .ok_or_else(|| ApiError::Unauthorized("identity_id required".to_string()))?;
    let author_identity_id = author_identity_id.or(Some(identity_id));
    let effective_owner_id = owner_id.or(Some(identity_id));
    if owner_type == "organization" {
        let org_id = effective_owner_id.ok_or_else(|| {
            ApiError::BadRequest(
                "organization_id is required when owner_type is organization".to_string(),
            )
        })?;
        require_org_member(&state, &agent_context, org_id, None).await?;
    }
    let tenant_id = resolve_skill_tenant(
        &state,
        identity_id,
        agent_context.tenant_id,
        tenant_id_hint,
        &owner_type,
        effective_owner_id,
    )
    .await?;

    // 检查 License 技能配额（仅当配置了 License 文件时生效，写库前）
    let license = LicenseService::new();
    if license.is_configured() {
        let current = state
            .skill_repo
            .count()
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        license.can_create_skill(current)?;
    }

    let upload_result = state
        .skill_git
        .process_upload(
            &zip_data,
            &subject,
            author_identity_id,
            &owner_type,
            effective_owner_id,
            tenant_id,
            &state.registry,
            &state.search,
            &state.skill_repo,
            &state.version_repo,
        )
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    // Audit log
    state
        .audit_repo
        .create(crate::db::repositories::audit::NewAuditLog {
            agent_id: Some(subject),
            action: "skill_uploaded".to_string(),
            resource_type: "skill".to_string(),
            resource_id: Some(upload_result.skill_id.clone()),
            details: serde_json::json!({
                "skill_name": upload_result.skill_name,
                "version": upload_result.version,
                "git_commit": upload_result.git_commit,
                "git_tag": upload_result.git_tag,
                "is_new_skill": upload_result.is_new_skill,
            }),
        })
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let response = crate::api::models::SkillUploadResponse {
        skill_id: upload_result.skill_id,
        skill_name: upload_result.skill_name,
        version: upload_result.version,
        git_commit: upload_result.git_commit,
        git_tag: upload_result.git_tag,
        git_repo_name: upload_result.git_repo_name,
        is_new_skill: upload_result.is_new_skill,
        files: upload_result.files,
        message: "Skill uploaded successfully".to_string(),
    };

    Ok((StatusCode::CREATED, Json(response)))
}

// --- Skill Upload Preview & Confirm Handlers ---

/// POST /api/v1/skills/upload/preview — 上传 ZIP 仅解压预览，不提交
pub async fn upload_skill_preview_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { subject: _, .. }: AgentContext,
    mut multipart: axum::extract::Multipart,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let mut zip_data: Option<Vec<u8>> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            let data = field
                .bytes()
                .await
                .map_err(|e| ApiError::BadRequest(format!("Failed to read file: {}", e)))?;
            zip_data = Some(data.to_vec());
        }
    }

    let zip_data = zip_data
        .ok_or_else(|| ApiError::BadRequest("ZIP file is required in 'file' field".to_string()))?;

    let preview = state
        .skill_git
        .preview_upload(&zip_data)
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    let response = crate::api::models::SkillUploadPreviewResponse {
        preview_id: preview.preview_id,
        metadata: crate::api::models::PreviewMetadataResponse {
            name: preview.metadata.name,
            description: preview.metadata.description,
            version: preview.metadata.version.unwrap_or_default(),
            tags: preview.metadata.tags,
            dependencies: preview.metadata.dependencies,
            compatibility: preview.metadata.compatibility,
        },
        files: preview
            .files
            .into_iter()
            .map(|f| crate::api::models::PreviewFileResponse {
                path: f.path,
                size: f.size,
            })
            .collect(),
        total_files: preview.total_files,
        total_size: preview.total_size,
    };

    Ok((StatusCode::OK, Json(response)))
}

/// GET /api/v1/skills/upload/preview/:preview_id/files/*path —  获取预览中文件内容
pub async fn get_preview_file_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { subject: _, .. }: AgentContext,
    axum::extract::Path((preview_id,)): axum::extract::Path<(String,)>,
    req: axum::http::Request<axum::body::Body>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    // Parse file_path from the URL path after /files/
    let uri_path = req.uri().path().to_string();
    let file_marker = "/files/";
    let file_path = match uri_path.find(file_marker) {
        Some(pos) => {
            let raw = &uri_path[pos + file_marker.len()..];
            percent_encoding::percent_decode_str(raw)
                .decode_utf8()
                .map_err(|e| ApiError::BadRequest(format!("Invalid file path encoding: {}", e)))?
                .to_string()
        }
        None => {
            return Err(ApiError::BadRequest(
                "File path not found in URL".to_string(),
            ));
        }
    };

    if file_path.is_empty() {
        return Err(ApiError::BadRequest("File path is required".to_string()));
    }

    let (content, content_type, size) = state
        .skill_git
        .get_preview_file(&preview_id, &file_path)
        .map_err(|e| match e {
        crate::models::error::AppError::FileNotFound(msg) => ApiError::NotFound(msg),
        _ => ApiError::BadRequest(e.to_string()),
    })?;

    let is_binary = content_type == "application/octet-stream";
    let text_content = if is_binary {
        format!("[Binary file: {} bytes, not displayable as text]", size)
    } else {
        String::from_utf8(content)
            .unwrap_or_else(|_| format!("[Cannot decode file as UTF-8: {} bytes]", size))
    };

    let response = crate::api::models::PreviewFileContentResponse {
        path: file_path,
        content: text_content,
        size,
        is_binary,
        content_type,
    };

    Ok((StatusCode::OK, Json(response)))
}

/// POST /api/v1/skills/upload/preview/:preview_id/confirm - 确认上传，提交 Git + DB
pub async fn confirm_skill_upload_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    axum::extract::Path((preview_id,)): axum::extract::Path<(String,)>,
    Json(body): Json<crate::api::models::ConfirmUploadBody>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;

    let subject = agent_context.subject.clone();
    let agent_org_id = agent_context.org_id;

    // 推断 owner_type：body 显式 → 自动（有 agent_org_id → organization，否则 user）
    let effective_owner_type = body.owner_type.as_deref().unwrap_or_else(|| {
        if agent_org_id.is_some() {
            "organization"
        } else {
            "user"
        }
    });

    let (owner_type, owner_id, actor_identity_id) = if effective_owner_type == "organization" {
        let org_id = body
            .organization_id
            .or(body.owner_id)
            .or(agent_org_id)
            .ok_or_else(|| {
                ApiError::BadRequest(
                    "organization_id is required when owner_type is organization".to_string(),
                )
            })?;

        // 组织 owner：super_admin / 该租户 tenant_admin / 组织成员
        let identity_id = require_org_member(&state, &agent_context, org_id, None).await?;
        ("organization".to_string(), Some(org_id), identity_id)
    } else {
        // 个人路径保持原有管理员校验；个人 Skill 自动归属本人
        let identity_id = require_admin(&state, &agent_context).await?;
        ("user".to_string(), Some(identity_id), identity_id)
    };

    let author_identity_id = body.author_identity_id.or(Some(actor_identity_id));
    let tenant_id = resolve_skill_tenant(
        &state,
        actor_identity_id,
        agent_context.tenant_id,
        None,
        &owner_type,
        owner_id,
    )
    .await?;

    // 检查 License 技能配额（仅当配置了 License 文件时生效，写库前）
    let license = LicenseService::new();
    if license.is_configured() {
        let current = state
            .skill_repo
            .count()
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        license.can_create_skill(current)?;
    }

    let upload_result = state
        .skill_git
        .confirm_upload_from_preview(
            &preview_id,
            &subject,
            author_identity_id,
            &owner_type,
            owner_id,
            tenant_id,
            &state.registry,
            &state.search,
            &state.skill_repo,
            &state.version_repo,
        )
        .await
        .map_err(|e| match e {
            crate::models::error::AppError::ValidationError(ref msg)
                if msg.contains("瀹屽叏鐩稿悓") =>
            {
                ApiError::BadRequest(msg.clone())
            }
            other => ApiError::BadRequest(other.to_string()),
        })?;

    // Audit log
    state
        .audit_repo
        .create(crate::db::repositories::audit::NewAuditLog {
            agent_id: Some(subject.clone()),
            action: "skill_uploaded".to_string(),
            resource_type: "skill".to_string(),
            resource_id: Some(upload_result.skill_id.clone()),
            details: serde_json::json!({
                "skill_name": upload_result.skill_name,
                "version": upload_result.version,
                "git_commit": upload_result.git_commit,
                "git_tag": upload_result.git_tag,
                "is_new_skill": upload_result.is_new_skill,
            }),
        })
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let response = crate::api::models::SkillUploadResponse {
        skill_id: upload_result.skill_id,
        skill_name: upload_result.skill_name,
        version: upload_result.version,
        git_commit: upload_result.git_commit,
        git_tag: upload_result.git_tag,
        git_repo_name: upload_result.git_repo_name,
        is_new_skill: upload_result.is_new_skill,
        files: upload_result.files,
        message: "Skill uploaded successfully".to_string(),
    };

    Ok((StatusCode::CREATED, Json(response)))
}

/// GET /api/v1/skills/:name/versions - list versions for a skill by name
pub async fn list_skill_versions_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    Path(skill_name): Path<String>,
    Query(query): Query<crate::api::models::ListVersionsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let identity_id =
        identity_id.ok_or_else(|| ApiError::Unauthorized("identity_id required".to_string()))?;
    require_skill_read_by_name(&state, identity_id, &skill_name).await?;
    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    let versions = state
        .version_repo
        .list_by_name(&skill_name, limit, offset)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let data: Vec<crate::api::models::SkillVersionResponse> = versions
        .into_iter()
        .map(|v| crate::api::models::SkillVersionResponse {
            id: v.id.to_string(),
            skill_name: v.skill_name,
            version: v.version,
            git_commit_hash: v.git_commit_hash,
            git_tag: v.git_tag,
            changelog: v.changelog,
            file_count: v.file_count,
            total_size_bytes: v.total_size_bytes,
            uploaded_by: v.uploaded_by,
            git_remote_url: v.git_remote_url,
            created_at: v.created_at.to_rfc3339(),
        })
        .collect();

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "data": data,
            "total": data.len(),
        })),
    ))
}

/// GET /api/v1/skills/:name/versions/diff - diff between two versions
pub async fn get_skill_version_diff_handler(
    State(state): State<ApiState>,
    agent_context @ AgentContext { identity_id, .. }: AgentContext,
    Path(skill_name): Path<String>,
    Query(query): Query<crate::api::models::VersionDiffQuery>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let identity_id =
        identity_id.ok_or_else(|| ApiError::Unauthorized("identity_id required".to_string()))?;
    require_skill_read_by_name(&state, identity_id, &skill_name).await?;
    let diff = state
        .skill_git
        .get_version_diff(&skill_name, &query.from, &query.to)
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;

    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "skill_name": skill_name,
            "from_version": query.from,
            "to_version": query.to,
            "diff": diff,
        })),
    ))
}
