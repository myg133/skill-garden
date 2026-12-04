//! Agent Plugins import/export handlers.

use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    Json,
};

use super::helpers::{
    check_skill_perm, require_admin, require_org_member, resolve_skill_tenant, ApiState,
};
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

    let tenant_id =
        resolve_skill_tenant(&state, identity_id, &effective_owner_type, Some(owner_id)).await?;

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
                tenant_id,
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

    let description = parsed
        .manifest
        .get("description")
        .and_then(serde_json::Value::as_str);
    use sha2::{Digest, Sha256};
    let package_sha256 = hex::encode(Sha256::digest(&zip_data));
    let plugin_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO agent_plugins (name, version, manifest, mcp_config, owner_type, owner_id, created_by, description, status, package_zip, package_sha256) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending_review', $9, $10) RETURNING id",
    )
    .bind(&plugin_name)
    .bind(&plugin_version)
    .bind(&parsed.manifest)
    .bind(&parsed.mcp_config)
    .bind(&effective_owner_type)
    .bind(owner_id)
    .bind(identity_id)
    .bind(description)
    .bind(&zip_data)
    .bind(&package_sha256)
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

#[derive(Debug, serde::Deserialize)]
pub struct PluginReviewBody {
    pub approve: bool,
    pub reason: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct PluginListQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub status: Option<String>,
}

async fn is_plugin_admin(state: &ApiState, identity_id: uuid::Uuid) -> Result<bool, ApiError> {
    if state
        .permission
        .is_super_admin(identity_id)
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?
    {
        return Ok(true);
    }
    state
        .permission
        .has_any_system_role(identity_id, &["marketplace_admin", "marketplace_reviewer"])
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))
}

async fn load_plugin_skills(
    state: &ApiState,
    plugin_id: uuid::Uuid,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT skill_id FROM agent_plugin_skills WHERE plugin_id = $1 ORDER BY skill_id",
    )
    .bind(plugin_id)
    .fetch_all(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|(skill_id,)| serde_json::json!({ "skill_id": skill_id }))
        .collect())
}

fn plugin_json(row: &sqlx::postgres::PgRow, skills: Vec<serde_json::Value>) -> serde_json::Value {
    use sqlx::Row;
    let manifest: serde_json::Value = row.get("manifest");
    let mcp_config: Option<serde_json::Value> = row.get("mcp_config");
    let package_sha256: Option<String> = row.get("package_sha256");
    let mcp_servers = mcp_config
        .as_ref()
        .and_then(|v| v.get("mcpServers"))
        .and_then(|v| v.as_object())
        .map(|servers| {
            servers
                .iter()
                .map(|(name, server)| {
                    serde_json::json!({
                        "name": name,
                        "type": server.get("type").and_then(|t| t.as_str()).unwrap_or("unknown")
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    serde_json::json!({
        "id": row.get::<uuid::Uuid, _>("id"),
        "name": row.get::<String, _>("name"),
        "version": row.get::<Option<String>, _>("version"),
        "description": row.get::<Option<String>, _>("description"),
        "status": row.get::<String, _>("status"),
        "marketplace_status": row.get::<Option<String>, _>("marketplace_status"),
        "visibility": row.get::<String, _>("visibility"),
        "install_count": row.get::<i32, _>("install_count"),
        "owner_type": row.get::<String, _>("owner_type"),
        "owner_id": row.get::<uuid::Uuid, _>("owner_id"),
        "review_comment": row.get::<Option<String>, _>("review_comment"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "manifest": manifest,
        "runtime_location": crate::services::agent_plugin::runtime_location(&manifest),
        "package_sha256": package_sha256,
        "mcp_servers": mcp_servers,
        "skills": skills,
    })
}

pub async fn list_plugins_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Query(query): Query<PluginListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let admin = is_plugin_admin(&state, identity_id).await?;
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);
    let status_filter = query.status.as_deref();

    let rows = sqlx::query(
        "SELECT id, name, version, description, status, marketplace_status, visibility, install_count, owner_type, owner_id, review_comment, created_at, manifest, mcp_config, package_sha256 \
         FROM agent_plugins \
         WHERE ($1 OR status = 'listed' OR owner_id = $2) \
           AND ($3::text IS NULL OR status = $3) \
         ORDER BY created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(admin)
    .bind(identity_id)
    .bind(status_filter)
    .bind(limit)
    .bind(offset)
    .fetch_all(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        use sqlx::Row;
        let id: uuid::Uuid = row.get("id");
        data.push(plugin_json(row, load_plugin_skills(&state, id).await?));
    }
    Ok((StatusCode::OK, Json(serde_json::json!({ "data": data }))))
}

pub async fn get_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(plugin_id): Path<uuid::Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let admin = is_plugin_admin(&state, identity_id).await?;
    let row = sqlx::query(
        "SELECT id, name, version, description, status, marketplace_status, visibility, install_count, owner_type, owner_id, review_comment, created_at, manifest, mcp_config, package_sha256 \
         FROM agent_plugins WHERE id = $1",
    )
    .bind(plugin_id)
    .fetch_optional(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?
    .ok_or_else(|| ApiError::NotFound("Plugin not found".to_string()))?;
    let visible = admin || {
        use sqlx::Row;
        row.get::<String, _>("status") == "listed"
            || row.get::<uuid::Uuid, _>("owner_id") == identity_id
    };
    if !visible {
        return Err(ApiError::NotFound("Plugin not found".to_string()));
    }
    let skills = load_plugin_skills(&state, plugin_id).await?;
    Ok((StatusCode::OK, Json(plugin_json(&row, skills))))
}

pub async fn submit_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(plugin_id): Path<uuid::Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let admin = is_plugin_admin(&state, identity_id).await?;
    let owner_id: uuid::Uuid =
        sqlx::query_scalar("SELECT owner_id FROM agent_plugins WHERE id = $1")
            .bind(plugin_id)
            .fetch_optional(state.agent_repo.pool())
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
            .ok_or_else(|| ApiError::NotFound("Plugin not found".to_string()))?;
    if !admin && owner_id != identity_id {
        return Err(ApiError::Forbidden("Not the plugin owner".to_string()));
    }
    sqlx::query(
        "UPDATE agent_plugins SET status = 'pending_review', updated_at = NOW() \
         WHERE id = $1 AND status IN ('draft', 'rejected', 'delisted')",
    )
    .bind(plugin_id)
    .execute(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({"status": "pending_review"})),
    ))
}

pub async fn review_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(plugin_id): Path<uuid::Uuid>,
    Json(body): Json<PluginReviewBody>,
) -> Result<impl IntoResponse, ApiError> {
    super::helpers::require_marketplace_admin_only(&state, &agent_context).await?;
    let status = if body.approve { "listed" } else { "rejected" };
    sqlx::query(
        "UPDATE agent_plugins SET status = $1, marketplace_status = $1, review_comment = $2, \
         published_at = CASE WHEN $1 = 'listed' THEN NOW() ELSE published_at END, updated_at = NOW() \
         WHERE id = $3 AND status = 'pending_review'",
    )
    .bind(status)
    .bind(&body.reason)
    .bind(plugin_id)
    .execute(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok((StatusCode::OK, Json(serde_json::json!({"status": status}))))
}

pub async fn delist_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(plugin_id): Path<uuid::Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let admin = is_plugin_admin(&state, identity_id).await?;
    let owner_id: uuid::Uuid =
        sqlx::query_scalar("SELECT owner_id FROM agent_plugins WHERE id = $1")
            .bind(plugin_id)
            .fetch_optional(state.agent_repo.pool())
            .await
            .map_err(|e| ApiError::InternalError(e.to_string()))?
            .ok_or_else(|| ApiError::NotFound("Plugin not found".to_string()))?;
    if !admin && owner_id != identity_id {
        return Err(ApiError::Forbidden("Not the plugin owner".to_string()));
    }
    sqlx::query(
        "UPDATE agent_plugins SET status = 'delisted', marketplace_status = 'delisted', updated_at = NOW() WHERE id = $1",
    )
    .bind(plugin_id)
    .execute(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({"status": "delisted"})),
    ))
}

pub async fn install_plugin_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(plugin_id): Path<uuid::Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let identity_id = agent_context.require_identity()?;
    let admin = is_plugin_admin(&state, identity_id).await?;
    let row = sqlx::query(
        "SELECT name, version, status, owner_id, package_zip FROM agent_plugins WHERE id = $1",
    )
    .bind(plugin_id)
    .fetch_optional(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?
    .ok_or_else(|| ApiError::NotFound("Plugin not found".to_string()))?;
    use sqlx::Row;
    let status: String = row.get("status");
    let owner_id: uuid::Uuid = row.get("owner_id");
    if status != "listed" && !admin && owner_id != identity_id {
        return Err(ApiError::Forbidden("Plugin is not listed".to_string()));
    }
    let package: Option<Vec<u8>> = row.get("package_zip");
    let package =
        package.ok_or_else(|| ApiError::NotFound("Plugin package is unavailable".to_string()))?;
    if status == "listed" {
        let _ =
            sqlx::query("UPDATE agent_plugins SET install_count = install_count + 1 WHERE id = $1")
                .bind(plugin_id)
                .execute(state.agent_repo.pool())
                .await;
    }
    let name: String = row.get("name");
    let version: Option<String> = row.get("version");
    let filename = format!(
        "{}-{}.zip",
        name,
        version.unwrap_or_else(|| "plugin".to_string())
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
    Ok((headers, package))
}

#[derive(Debug, serde::Deserialize)]
pub struct ProbeMcpBody {
    #[serde(default)]
    server: Option<String>,
}

fn expand_plugin_path(value: &str, root: &str, data: &str) -> String {
    value
        .replace("${PLUGIN_ROOT}", root)
        .replace("${PLUGIN_DATA}", data)
}

fn plugin_relative_to_container(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("./") {
        format!("/plugin/{}", rest)
    } else {
        path.to_string()
    }
}

async fn read_jsonrpc_line(
    reader: &mut tokio::io::BufReader<tokio::process::ChildStdout>,
    id: u64,
) -> Result<serde_json::Value, String> {
    use tokio::io::AsyncBufReadExt;
    loop {
        let mut line = String::new();
        let read = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            reader.read_line(&mut line),
        )
        .await
        .map_err(|_| "Timed out waiting for MCP response".to_string())?
        .map_err(|e| e.to_string())?;
        if read == 0 {
            return Err("MCP process closed stdout".to_string());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        if value.get("id").and_then(|v| v.as_u64()) == Some(id) {
            return Ok(value);
        }
    }
}

/// POST /api/v1/admin/plugins/:id/mcp/probe
/// Start the plugin's first stdio MCP server in a locked-down Docker container,
/// complete initialize + tools/list, and return the tool list.
pub async fn probe_plugin_mcp_handler(
    State(state): State<ApiState>,
    agent_context: AgentContext,
    Path(plugin_id): Path<uuid::Uuid>,
    Json(body): Json<ProbeMcpBody>,
) -> Result<impl IntoResponse, ApiError> {
    super::helpers::require_marketplace_admin_only(&state, &agent_context).await?;
    use sqlx::Row;
    let row = sqlx::query(
        "SELECT name, version, manifest, mcp_config, package_zip FROM agent_plugins WHERE id = $1",
    )
    .bind(plugin_id)
    .fetch_optional(state.agent_repo.pool())
    .await
    .map_err(|e| ApiError::InternalError(e.to_string()))?
    .ok_or_else(|| ApiError::NotFound("Plugin not found".to_string()))?;
    let manifest: serde_json::Value = row.get("manifest");
    if crate::services::agent_plugin::runtime_location(&manifest) != "server" {
        return Err(ApiError::BadRequest(
            "Plugin runtime.location is 'client'; server-side execution is disabled".to_string(),
        ));
    }
    let package: Option<Vec<u8>> = row.get("package_zip");
    let package =
        package.ok_or_else(|| ApiError::BadRequest("Plugin package is unavailable".to_string()))?;
    let mcp: Option<serde_json::Value> = row.get("mcp_config");
    let mcp = mcp.ok_or_else(|| ApiError::BadRequest("Plugin has no mcp.json".to_string()))?;
    let servers = mcp
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .ok_or_else(|| ApiError::BadRequest("mcp.json has no mcpServers".to_string()))?;
    let selected_name = body.server.clone();
    let (server_name, server) = match selected_name {
        Some(name) => servers
            .get(&name)
            .map(|server| (name, server))
            .ok_or_else(|| ApiError::NotFound("MCP server not found".to_string()))?,
        None => servers
            .iter()
            .find(|(_, server)| server.get("type").and_then(|v| v.as_str()) == Some("stdio"))
            .map(|(name, server)| (name.clone(), server))
            .ok_or_else(|| ApiError::BadRequest("No stdio MCP server in plugin".to_string()))?,
    };
    if server.get("type").and_then(|v| v.as_str()) != Some("stdio") {
        return Err(ApiError::BadRequest(
            "Only stdio MCP servers can be probed locally".to_string(),
        ));
    }
    let image = std::env::var("SKILLGARDEN_PLUGIN_RUNTIME_IMAGE").map_err(|_| {
        ApiError::BadRequest(
            "SKILLGARDEN_PLUGIN_RUNTIME_IMAGE is not configured; refusing to execute plugin code"
                .to_string(),
        )
    })?;

    let data_dir = std::env::var("SKILLGARDEN_DATA_DIR").unwrap_or_else(|_| "./data".to_string());
    let base = std::path::PathBuf::from(data_dir)
        .join("plugins")
        .join(plugin_id.to_string());
    let root = base.join("root");
    let data = base.join("data");
    std::fs::create_dir_all(&data).map_err(|e| ApiError::InternalError(e.to_string()))?;
    if root.exists() {
        std::fs::remove_dir_all(&root).map_err(|e| ApiError::InternalError(e.to_string()))?;
    }
    std::fs::create_dir_all(&root).map_err(|e| ApiError::InternalError(e.to_string()))?;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package))
        .map_err(|e| ApiError::BadRequest(format!("Invalid plugin package: {}", e)))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| ApiError::BadRequest(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let path = crate::services::skill_git::sanitize_path(entry.name())
            .map_err(|e| ApiError::BadRequest(e.to_string()))?;
        let target = root.join(&path);
        if !target.starts_with(&root) {
            return Err(ApiError::BadRequest("Plugin path escapes root".to_string()));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ApiError::InternalError(e.to_string()))?;
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes)
            .map_err(|e| ApiError::InternalError(e.to_string()))?;
        std::fs::write(&target, bytes).map_err(|e| ApiError::InternalError(e.to_string()))?;
        #[cfg(unix)]
        if entry
            .unix_mode()
            .map(|mode| mode & 0o111 != 0)
            .unwrap_or(false)
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
    }

    let root_str = "/plugin";
    let data_str = "/data";
    let command = server
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::BadRequest("MCP command is required".to_string()))?;
    let container_command = plugin_relative_to_container(command);
    let args = server
        .get("args")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str())
                .map(|v| expand_plugin_path(v, root_str, data_str))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut docker = tokio::process::Command::new("docker");
    docker
        .arg("run")
        .arg("--rm")
        .arg("-i")
        .arg("--network")
        .arg("none")
        .arg("--read-only")
        .arg("--tmpfs")
        .arg("/tmp:rw,noexec,nosuid,size=64m")
        .arg("--memory")
        .arg("512m")
        .arg("--cpus")
        .arg("1")
        .arg("--pids-limit")
        .arg("256")
        .arg("--security-opt")
        .arg("no-new-privileges")
        .arg("-v")
        .arg(format!("{}:/plugin:ro", root.display()))
        .arg("-v")
        .arg(format!("{}:/data:rw", data.display()))
        .arg("-w")
        .arg("/plugin")
        .arg("-e")
        .arg("PLUGIN_ROOT=/plugin")
        .arg("-e")
        .arg("PLUGIN_DATA=/data");
    if let Some(env) = server.get("env").and_then(|v| v.as_object()) {
        for (key, value) in env {
            if key == "PLUGIN_ROOT" || key == "PLUGIN_DATA" {
                continue;
            }
            if let Some(value) = value.as_str() {
                docker.arg("-e").arg(format!(
                    "{}={}",
                    key,
                    expand_plugin_path(value, root_str, data_str)
                ));
            }
        }
    }
    if let Some(cwd) = server.get("cwd").and_then(|v| v.as_str()) {
        docker.arg("-w").arg(expand_plugin_path(
            &plugin_relative_to_container(cwd),
            root_str,
            data_str,
        ));
    }
    docker.arg(&image).arg(container_command).args(&args);
    docker.stdin(std::process::Stdio::piped());
    docker.stdout(std::process::Stdio::piped());
    docker.stderr(std::process::Stdio::piped());

    let mut child = docker
        .spawn()
        .map_err(|e| ApiError::InternalError(format!("Failed to start docker: {}", e)))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ApiError::InternalError("MCP stdin unavailable".to_string()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ApiError::InternalError("MCP stdout unavailable".to_string()))?;
    let mut reader = tokio::io::BufReader::new(stdout);

    let initialize = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "skillgarden", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    use tokio::io::AsyncWriteExt;
    stdin
        .write_all(format!("{}\n", initialize).as_bytes())
        .await
        .map_err(|e| ApiError::InternalError(format!("Write initialize: {}", e)))?;
    stdin
        .flush()
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let init_response = read_jsonrpc_line(&mut reader, 1)
        .await
        .map_err(ApiError::BadRequest)?;
    if let Some(error) = init_response.get("error") {
        let _ = child.kill().await;
        return Err(ApiError::BadRequest(format!(
            "MCP initialize failed: {}",
            error
        )));
    }
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;
    stdin
        .flush()
        .await
        .map_err(|e| ApiError::InternalError(e.to_string()))?;

    let tools_response = read_jsonrpc_line(&mut reader, 2)
        .await
        .map_err(ApiError::BadRequest)?;
    let _ = child.kill().await;
    let tools = tools_response
        .get("result")
        .and_then(|v| v.get("tools"))
        .cloned()
        .unwrap_or_else(|| serde_json::json!([]));
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "server": server_name,
            "sandbox": "docker",
            "plugin_data": data,
            "server_info": init_response.get("result").cloned().unwrap_or(serde_json::Value::Null),
            "tools": tools,
        })),
    ))
}
