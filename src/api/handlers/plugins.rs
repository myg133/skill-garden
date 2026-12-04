//! Agent Plugins import/export handlers.

use axum::{
    extract::{Multipart, Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    Json,
};

use super::helpers::{check_skill_perm, require_admin, require_org_member, ApiState};
use crate::api::error::ApiError;
use crate::api::jwt::{AgentContext, SCOPE_SKILLS_READ, SCOPE_SKILLS_WRITE};
use crate::services::agent_plugin;
use crate::services::SkillAction;

/// GET /api/v1/skills/:id/plugin-package
/// Export one skill as an Agent Plugins 1.0 package.
pub async fn export_skill_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(skill_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_READ)?;
    let identity_id = agent_context.require_identity()?;

    let skill = state
        .registry
        .get_skill(&skill_id)
        .await
        .map_err(|e| ApiError::NotFound(format!("Skill {} not found: {}", skill_id, e)))?;
    check_skill_perm(&state, Some(identity_id), &skill, SkillAction::Read).await?;

    let repo = state.skill_git.repo_path(&skill.name);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if repo.join(".git").exists() {
        let paths = state
            .skill_git
            .list_files_at_version(&skill.name, &skill.version)
            .unwrap_or_default();
        let repo_root = repo.canonicalize().ok();
        for path in paths {
            if path == ".git" || path.starts_with(".git/") {
                continue;
            }
            let full = repo.join(&path);
            let Some(root) = repo_root.as_ref() else {
                continue;
            };
            let Ok(canonical) = full.canonicalize() else {
                continue;
            };
            if !canonical.starts_with(root) || !canonical.is_file() {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&canonical) {
                files.push((path, bytes));
            }
        }
    }
    if files.is_empty() {
        files.push(("SKILL.md".to_string(), skill.content.as_bytes().to_vec()));
    }

    let author_name = match skill.author_identity_id {
        Some(identity_id) => state
            .identity
            .get(identity_id)
            .await
            .ok()
            .flatten()
            .map(|identity| identity.display_name.unwrap_or(identity.name)),
        None => None,
    };
    let bytes = agent_plugin::build_export_zip(&skill, files, author_name)
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    let filename = format!(
        "{}-plugin.zip",
        agent_plugin::standard_skill_name(&skill.name)
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{}\"", filename))
            .map_err(|e| ApiError::InternalError(e.to_string()))?,
    );
    Ok((headers, bytes))
}

/// POST /api/v1/plugins/import
/// Import an Agent Plugins 1.0 ZIP. Skills go through the normal skill pipeline;
/// `mcp.json` is stored as inert metadata and never executed.
pub async fn import_agent_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, ApiError> {
    agent_context.require_scope(SCOPE_SKILLS_WRITE)?;
    let identity_id = require_admin(&state, &agent_context).await?;
    let subject = agent_context.subject.clone();
    let agent_org_id = agent_context.org_id;

    let mut zip_data: Option<Vec<u8>> = None;
    let mut owner_type = "user".to_string();
    let mut organization_id = None;
    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name().unwrap_or_default() {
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
            "organization_id" => {
                let value = field.text().await.unwrap_or_default();
                if !value.is_empty() {
                    organization_id = uuid::Uuid::parse_str(&value).ok();
                }
            }
            _ => {}
        }
    }
    let zip_data = zip_data
        .ok_or_else(|| ApiError::BadRequest("ZIP file is required in 'file' field".to_string()))?;

    let parsed = agent_plugin::parse_plugin_package(&zip_data)
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    if parsed.skills.is_empty() && parsed.mcp_config.is_none() {
        return Err(ApiError::BadRequest(
            "Plugin contains no supported components (skills or MCP servers)".to_string(),
        ));
    }

    let (effective_owner_type, owner_id) = if owner_type == "organization" {
        let org_id = organization_id.or(agent_org_id).ok_or_else(|| {
            ApiError::BadRequest(
                "organization_id is required when owner_type is organization".to_string(),
            )
        })?;
        require_org_member(&state, &agent_context, org_id, None).await?;
        ("organization".to_string(), org_id)
    } else {
        ("user".to_string(), identity_id)
    };

    let plugin_name = parsed
        .manifest
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let plugin_version = parsed
        .manifest
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);

    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM agent_plugins WHERE owner_id = $1 AND name = $2 AND COALESCE(version, '') = COALESCE($3, ''))",
    )
    .bind(owner_id)
    .bind(&plugin_name)
    .bind(plugin_version.as_deref())
    .fetch_one(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;
    if exists {
        return Err(ApiError::Conflict(format!(
            "Plugin {} {} already exists",
            plugin_name,
            plugin_version.as_deref().unwrap_or("")
        )));
    }

    let mut imported = Vec::new();
    for skill in &parsed.skills {
        let skill_zip = agent_plugin::build_skill_zip(&skill.files)
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        let result = state
            .skill_git
            .process_upload(
                &skill_zip,
                &subject,
                Some(identity_id),
                &effective_owner_type,
                Some(owner_id),
                &state.registry,
                &state.search,
                &state.skill_repo,
                &state.version_repo,
            )
            .await
            .map_err(|e| ApiError::BadRequest(e.to_string()))?;
        imported.push(agent_plugin::ImportedSkillRef {
            skill_id: result.skill_id,
            skill_name: result.skill_name,
            version: result.version,
        });
    }

    let plugin_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO agent_plugins (name, version, manifest, mcp_config, owner_type, owner_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(&plugin_name)
    .bind(&plugin_version)
    .bind(&parsed.manifest)
    .bind(&parsed.mcp_config)
    .bind(&effective_owner_type)
    .bind(owner_id)
    .bind(identity_id)
    .fetch_one(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;

    for skill in &imported {
        sqlx::query(
            "INSERT INTO agent_plugin_skills (plugin_id, skill_id) VALUES ($1, $2) \
             ON CONFLICT DO NOTHING",
        )
        .bind(plugin_id)
        .bind(&skill.skill_id)
        .execute(state.agent_repo.pool())
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    }

    let mcp_servers = parsed
        .mcp_config
        .as_ref()
        .and_then(|config| config.get("mcpServers"))
        .and_then(serde_json::Value::as_object)
        .map(|servers| servers.len())
        .unwrap_or(0);

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "plugin_id": plugin_id,
            "name": plugin_name,
            "version": plugin_version,
            "skills": imported.iter().map(|s| serde_json::json!({
                "skill_id": s.skill_id,
                "name": s.skill_name,
                "version": s.version,
            })).collect::<Vec<_>>(),
            "mcp_servers": mcp_servers,
            "mcp_config_stored": parsed.mcp_config.is_some(),
            "message": "Agent Plugin imported; MCP configuration is stored only and not executed."
        })),
    ))
}
