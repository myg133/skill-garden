//! Agent Plugins 1.0 compatibility.
//!
//! The specification defines a portable directory package:
//! `plugin.json` + `skills/<name>/SKILL.md` + optional `mcp.json`.
//! Imported MCP configuration is stored as inert metadata and never executed.

use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Write};

use serde_json::{json, Value};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::models::error::AppError;
use crate::models::skill::Skill;
use crate::services::skill_git::{parse_skill_md_frontmatter, sanitize_path};

pub const PLUGIN_SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
pub const MCP_SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json";
pub const EXTENSION_NAMESPACE: &str = "com.skillgarden";

const MAX_PACKAGE_BYTES: usize = 50 * 1024 * 1024;
const MAX_FILES: usize = 5000;

#[derive(Debug, Clone)]
pub struct ParsedPluginSkill {
    pub dir_name: String,
    pub name: String,
    pub content: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct ParsedPlugin {
    pub manifest: Value,
    pub mcp_config: Option<Value>,
    pub skills: Vec<ParsedPluginSkill>,
}

#[derive(Debug, Clone)]
pub struct ImportedSkillRef {
    pub skill_id: String,
    pub skill_name: String,
    pub version: String,
}

fn validation(message: impl Into<String>) -> AppError {
    AppError::ValidationError(message.into())
}

/// Plugin name constraints: 1-64, lowercase alnum/hyphen/period,
/// alphanumeric boundaries, no `--`/`..`.
pub fn is_valid_plugin_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
    {
        return false;
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() || !bytes[bytes.len() - 1].is_ascii_alphanumeric() {
        return false;
    }
    !name.contains("--") && !name.contains("..")
}

/// Agent Skills name constraints: 1-64, lowercase alnum/hyphen only,
/// no leading/trailing hyphen, no `--`.
pub fn is_valid_skill_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return false;
    }
    let bytes = name.as_bytes();
    bytes[0].is_ascii_alphanumeric()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && !name.contains("--")
}

/// Convert an existing skill name into a conformant Agent Skills directory name.
pub fn standard_skill_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_hyphen = false;
    for ch in name.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            last_hyphen = false;
        } else if !last_hyphen {
            out.push('-');
            last_hyphen = true;
        }
    }
    let mut trimmed = out.trim_matches('-').chars().take(64).collect::<String>();
    while trimmed.ends_with('-') {
        trimmed.pop();
    }
    if trimmed.is_empty() {
        "skill".to_string()
    } else {
        trimmed
    }
}

fn ensure_frontmatter_name(content: &str, name: &str, description: &str) -> String {
    let trimmed = content.trim_start_matches('\u{feff}');
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let fm = &rest[..end];
            let body = &rest[end + 4..];
            let mut lines: Vec<&str> = fm
                .lines()
                .filter(|line| !line.trim_start().starts_with("name:"))
                .collect();
            lines.insert(0, "");
            let reconstructed = format!("name: {}\n{}", name, lines.join("\n"));
            return format!("---\n{}\n---{}", reconstructed.trim_end(), body);
        }
    }
    let safe_description = description.replace('\n', " ").replace('\r', " ");
    format!(
        "---\nname: {}\ndescription: {}\n---\n\n{}",
        name, safe_description, trimmed
    )
}

fn guess_author_name(skill: &Skill) -> String {
    if skill.author_agent_id.trim().is_empty() {
        "SkillGarden".to_string()
    } else {
        skill.author_agent_id.clone()
    }
}

/// Build a standards-compliant plugin package from a single SkillGarden skill.
pub fn build_export_zip(
    skill: &Skill,
    files: Vec<(String, Vec<u8>)>,
    author_name: Option<String>,
) -> Result<Vec<u8>, AppError> {
    let skill_dir = standard_skill_name(&skill.name);
    let plugin_name = skill_dir.clone();
    if !is_valid_plugin_name(&plugin_name) || !is_valid_skill_name(&skill_dir) {
        return Err(validation("Unable to derive a conformant plugin name"));
    }
    let version = if skill.version.trim().is_empty() {
        "1.0.0".to_string()
    } else {
        skill.version.clone()
    };
    let manifest = json!({
        "$schema": PLUGIN_SCHEMA,
        "name": plugin_name,
        "version": version,
        "description": skill.description,
        "author": { "name": author_name.unwrap_or_else(|| guess_author_name(skill)) },
        "keywords": skill.tags,
        "extensions": {
            EXTENSION_NAMESPACE: {
                "skill_id": skill.id,
                "original_name": skill.name,
                "owner_type": skill.owner_type,
                "owner_id": skill.owner_id,
                "visibility": skill.visibility.as_str(),
                "marketplace_status": skill.marketplace_status,
                "status": skill.status
            }
        }
    });

    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    entries.insert(
        "plugin.json".to_string(),
        serde_json::to_vec_pretty(&manifest)
            .map_err(|e| AppError::InternalError(format!("Serialize plugin.json: {}", e)))?,
    );

    let mut has_skill_md = false;
    for (path, bytes) in files {
        let safe = sanitize_path(&path)?;
        if safe == "SKILL.md" {
            has_skill_md = true;
            entries.insert(
                format!("skills/{}/SKILL.md", skill_dir),
                ensure_frontmatter_name(
                    &String::from_utf8_lossy(&bytes),
                    &skill_dir,
                    &skill.description,
                )
                .into_bytes(),
            );
        } else {
            entries.insert(format!("skills/{}/{}", skill_dir, safe), bytes);
        }
    }
    if !has_skill_md {
        entries.insert(
            format!("skills/{}/SKILL.md", skill_dir),
            ensure_frontmatter_name(&skill.content, &skill_dir, &skill.description).into_bytes(),
        );
    }

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in entries {
        zip.start_file(path, SimpleFileOptions::default())
            .map_err(|e| AppError::InternalError(format!("Create plugin zip entry: {}", e)))?;
        zip.write_all(&bytes)
            .map_err(|e| AppError::InternalError(format!("Write plugin zip entry: {}", e)))?;
    }
    Ok(zip
        .finish()
        .map_err(|e| AppError::InternalError(format!("Finish plugin zip: {}", e)))?
        .into_inner())
}

/// Build a per-skill ZIP accepted by the existing skill upload pipeline.
pub fn build_skill_zip(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, AppError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        zip.start_file(sanitize_path(path)?, SimpleFileOptions::default())
            .map_err(|e| AppError::InternalError(format!("Create skill zip entry: {}", e)))?;
        zip.write_all(bytes)
            .map_err(|e| AppError::InternalError(format!("Write skill zip entry: {}", e)))?;
    }
    Ok(zip
        .finish()
        .map_err(|e| AppError::InternalError(format!("Finish skill zip: {}", e)))?
        .into_inner())
}

pub fn parse_plugin_package(zip_data: &[u8]) -> Result<ParsedPlugin, AppError> {
    if zip_data.len() > MAX_PACKAGE_BYTES {
        return Err(validation("Plugin package exceeds 50MB limit"));
    }
    let mut archive = ZipArchive::new(Cursor::new(zip_data))
        .map_err(|e| validation(format!("Invalid plugin ZIP: {}", e)))?;
    if archive.len() > MAX_FILES {
        return Err(validation("Plugin package contains too many files"));
    }

    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total_size = 0usize;
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| validation(format!("Read plugin ZIP entry: {}", e)))?;
        if file.is_dir() {
            continue;
        }
        let path = sanitize_path(file.name())?;
        if file
            .unix_mode()
            .map(|mode| mode & 0o170000 == 0o120000)
            .unwrap_or(false)
        {
            return Err(validation(format!(
                "Symlink entries are not allowed: {}",
                path
            )));
        }
        if entries.contains_key(&path) {
            return Err(validation(format!("Duplicate plugin entry: {}", path)));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|e| validation(format!("Read plugin entry: {}", e)))?;
        total_size += bytes.len();
        if total_size > MAX_PACKAGE_BYTES {
            return Err(validation("Unpacked plugin exceeds 50MB limit"));
        }
        entries.insert(path, bytes);
    }

    let manifest_bytes = entries
        .get("plugin.json")
        .ok_or_else(|| validation("plugin.json is required at the plugin root"))?;
    let manifest: Value = serde_json::from_slice(manifest_bytes)
        .map_err(|e| validation(format!("plugin.json is not valid JSON: {}", e)))?;
    validate_manifest(&manifest)?;

    let mcp_config = match entries.get("mcp.json") {
        Some(bytes) => {
            let value: Value = serde_json::from_slice(bytes)
                .map_err(|e| validation(format!("mcp.json is not valid JSON: {}", e)))?;
            validate_mcp_config(&value)?;
            Some(value)
        }
        None => None,
    };

    let mut skill_files: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for (path, bytes) in &entries {
        let Some(rest) = path.strip_prefix("skills/") else {
            continue;
        };
        let Some((dir, file_path)) = rest.split_once('/') else {
            continue;
        };
        if dir.is_empty() || file_path.is_empty() {
            continue;
        }
        skill_files
            .entry(dir.to_string())
            .or_default()
            .insert(file_path.to_string(), bytes.clone());
    }

    let mut skills = Vec::new();
    for (dir_name, files) in skill_files {
        let Some(skill_md) = files.get("SKILL.md") else {
            continue;
        };
        let content = String::from_utf8(skill_md.clone())
            .map_err(|_| validation(format!("skills/{}/SKILL.md is not UTF-8", dir_name)))?;
        let metadata = parse_skill_md_frontmatter(&content)?;
        if !is_valid_skill_name(&dir_name) {
            return Err(validation(format!(
                "Invalid skill directory name: {}",
                dir_name
            )));
        }
        if metadata.name != dir_name {
            return Err(validation(format!(
                "SKILL.md name '{}' does not match directory '{}'",
                metadata.name, dir_name
            )));
        }
        if metadata.description.is_empty() || metadata.description.len() > 1024 {
            return Err(validation(format!(
                "Skill '{}' description must be 1-1024 characters",
                dir_name
            )));
        }
        validate_optional_skill_fields(&content, &dir_name)?;
        skills.push(ParsedPluginSkill {
            dir_name,
            name: metadata.name,
            content,
            files,
        });
    }

    Ok(ParsedPlugin {
        manifest,
        mcp_config,
        skills,
    })
}

fn validate_optional_skill_fields(content: &str, skill_name: &str) -> Result<(), AppError> {
    let trimmed = content.trim_start_matches('\u{feff}');
    let Some(rest) = trimmed.strip_prefix("---") else {
        return Ok(());
    };
    let Some(end) = rest.find("\n---") else {
        return Ok(());
    };
    let frontmatter = &rest[..end];
    let mut in_metadata = false;
    for line in frontmatter.lines() {
        let is_indented = line.starts_with(' ') || line.starts_with('\t');
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() || trimmed_line.starts_with('#') {
            continue;
        }
        if !is_indented {
            in_metadata = false;
            let Some((key, value)) = trimmed_line.split_once(':') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "license" | "allowed-tools" => {
                    if value.is_empty() || value.starts_with('[') || value.starts_with('{') {
                        return Err(validation(format!(
                            "Skill '{}': {} must be a string",
                            skill_name, key
                        )));
                    }
                }
                "compatibility" => {
                    if value.is_empty() || value.len() > 500 {
                        return Err(validation(format!(
                            "Skill '{}': compatibility must be 1-500 characters",
                            skill_name
                        )));
                    }
                }
                "metadata" => {
                    in_metadata = true;
                    if !value.is_empty() && value != "{}" {
                        return Err(validation(format!(
                            "Skill '{}': metadata must be a string map",
                            skill_name
                        )));
                    }
                }
                _ => {}
            }
        } else if in_metadata {
            let Some((key, value)) = trimmed_line.split_once(':') else {
                return Err(validation(format!(
                    "Skill '{}': metadata entry must be 'key: value'",
                    skill_name
                )));
            };
            if key.trim().is_empty()
                || value.trim().is_empty()
                || value.trim().starts_with('[')
                || value.trim().starts_with('{')
            {
                return Err(validation(format!(
                    "Skill '{}': metadata values must be strings",
                    skill_name
                )));
            }
        }
    }
    Ok(())
}

/// Runtime placement declared under `extensions.com.skillgarden.runtime.location`.
/// Client-side is the safe default: the server must not execute plugin code.
pub fn runtime_location(manifest: &Value) -> &str {
    for namespace in [EXTENSION_NAMESPACE, "com.aionhive"] {
        if let Some(location) = manifest
            .get("extensions")
            .and_then(|v| v.get(namespace))
            .and_then(|v| v.get("runtime"))
            .and_then(|v| v.get("location"))
            .and_then(|v| v.as_str())
        {
            return location;
        }
    }
    "client"
}

fn validate_runtime_extension(manifest: &Value) -> Result<(), AppError> {
    let runtime = manifest
        .get("extensions")
        .and_then(|v| v.get(EXTENSION_NAMESPACE).or_else(|| v.get("com.aionhive")))
        .and_then(|v| v.get("runtime"));
    let Some(runtime) = runtime else {
        return Ok(());
    };
    let runtime = runtime
        .as_object()
        .ok_or_else(|| validation("extensions.com.skillgarden.runtime must be an object"))?;
    if let Some(location) = runtime.get("location") {
        let location = location
            .as_str()
            .ok_or_else(|| validation("runtime.location must be a string"))?;
        if location != "client" && location != "server" {
            return Err(validation("runtime.location must be 'client' or 'server'"));
        }
    }
    if let Some(platforms) = runtime.get("platforms") {
        if !platforms
            .as_array()
            .map(|items| items.iter().all(Value::is_string))
            .unwrap_or(false)
        {
            return Err(validation("runtime.platforms must be an array of strings"));
        }
    }
    if let Some(entrypoint) = runtime.get("entrypoint") {
        if !entrypoint.is_string() {
            return Err(validation("runtime.entrypoint must be a string"));
        }
    }
    Ok(())
}

fn validate_manifest(value: &Value) -> Result<(), AppError> {
    let obj = value
        .as_object()
        .ok_or_else(|| validation("plugin.json must be a JSON object"))?;
    let schema = obj
        .get("$schema")
        .and_then(Value::as_str)
        .ok_or_else(|| validation("plugin.json: $schema is required"))?;
    if schema != PLUGIN_SCHEMA {
        return Err(validation(format!("Unsupported plugin schema: {}", schema)));
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| validation("plugin.json: name is required"))?;
    if !is_valid_plugin_name(name) {
        return Err(validation(format!(
            "plugin.json: invalid plugin name '{}'",
            name
        )));
    }
    for key in [
        "version",
        "description",
        "homepage",
        "repository",
        "license",
    ] {
        if let Some(field) = obj.get(key) {
            if !field.is_string() {
                return Err(validation(format!("plugin.json: {} must be a string", key)));
            }
        }
    }
    if let Some(keywords) = obj.get("keywords") {
        let valid = keywords
            .as_array()
            .map(|items| items.iter().all(Value::is_string))
            .unwrap_or(false);
        if !valid {
            return Err(validation(
                "plugin.json: keywords must be an array of strings",
            ));
        }
    }
    if let Some(author) = obj.get("author") {
        let author = author
            .as_object()
            .ok_or_else(|| validation("plugin.json: author must be an object"))?;
        for (key, field) in author {
            if !["name", "email", "url"].contains(&key.as_str()) || !field.is_string() {
                return Err(validation(format!(
                    "plugin.json: invalid author field '{}'",
                    key
                )));
            }
        }
    }
    if let Some(extensions) = obj.get("extensions") {
        if !extensions.is_object() {
            return Err(validation("plugin.json: extensions must be an object"));
        }
    }
    validate_runtime_extension(value)?;
    Ok(())
}

fn is_local_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://localhost")
        || lower.starts_with("http://127.")
        || lower.starts_with("http://[::1]")
}

fn validate_mcp_config(value: &Value) -> Result<(), AppError> {
    let obj = value
        .as_object()
        .ok_or_else(|| validation("mcp.json must be a JSON object"))?;
    if obj
        .get("$schema")
        .and_then(Value::as_str)
        .unwrap_or_default()
        != MCP_SCHEMA
    {
        return Err(validation("mcp.json: unsupported $schema"));
    }
    let servers = obj
        .get("mcpServers")
        .and_then(Value::as_object)
        .ok_or_else(|| validation("mcp.json: mcpServers object is required"))?;

    for (name, server) in servers {
        let server = server
            .as_object()
            .ok_or_else(|| validation(format!("mcp.json: server '{}' must be an object", name)))?;
        let transport = server
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| validation(format!("mcp.json: server '{}' type is required", name)))?;
        let allowed: &[&str] = match transport {
            "stdio" => &["type", "command", "args", "env", "cwd"],
            "streamable-http" | "sse" => &["type", "url", "headers"],
            _ => &[],
        };
        if let Some(key) = server.keys().find(|key| !allowed.contains(&key.as_str())) {
            return Err(validation(format!(
                "mcp.json: server '{}' has unknown field '{}'",
                name, key
            )));
        }
        match transport {
            "stdio" => {
                let command = server
                    .get("command")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        validation(format!("mcp.json: server '{}' command is required", name))
                    })?;
                if command.trim().is_empty() {
                    return Err(validation(format!(
                        "mcp.json: server '{}' command is empty",
                        name
                    )));
                }
                if let Some(args) = server.get("args") {
                    if !args
                        .as_array()
                        .map(|items| items.iter().all(Value::is_string))
                        .unwrap_or(false)
                    {
                        return Err(validation(format!(
                            "mcp.json: server '{}' args must be strings",
                            name
                        )));
                    }
                }
                if let Some(env) = server.get("env") {
                    if !env
                        .as_object()
                        .map(|items| items.values().all(Value::is_string))
                        .unwrap_or(false)
                    {
                        return Err(validation(format!(
                            "mcp.json: server '{}' env must be string values",
                            name
                        )));
                    }
                }
            }
            "streamable-http" | "sse" => {
                let url = server.get("url").and_then(Value::as_str).ok_or_else(|| {
                    validation(format!("mcp.json: server '{}' url is required", name))
                })?;
                if !(url.starts_with("https://") || is_local_http_url(url)) {
                    return Err(validation(format!(
                        "mcp.json: server '{}' must use HTTPS (or loopback HTTP)",
                        name
                    )));
                }
                if let Some(headers) = server.get("headers") {
                    let headers = headers.as_object().ok_or_else(|| {
                        validation(format!(
                            "mcp.json: server '{}' headers must be an object",
                            name
                        ))
                    })?;
                    let mut names = HashSet::new();
                    for (header, value) in headers {
                        if !value.is_string() || !names.insert(header.to_ascii_lowercase()) {
                            return Err(validation(format!(
                                "mcp.json: server '{}' has invalid/duplicate headers",
                                name
                            )));
                        }
                    }
                }
            }
            other => {
                return Err(validation(format!(
                    "mcp.json: server '{}' has unsupported transport '{}'",
                    name, other
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill_fixture() -> Skill {
        let mut skill = Skill::new(
            "Test Skill".to_string(),
            "A test skill".to_string(),
            vec!["demo".to_string()],
            "1.0.0".to_string(),
            "agent".to_string(),
            "---\nname: Test Skill\ndescription: A test skill\n---\n\nBody".to_string(),
        );
        skill.id = "skill-test-1.0.0".to_string();
        skill
    }

    #[test]
    fn export_layout_and_manifest_are_standard() {
        let skill = skill_fixture();
        let zip = build_export_zip(&skill, vec![], None).unwrap();
        let parsed = parse_plugin_package(&zip).unwrap();
        assert_eq!(parsed.manifest["name"], "test-skill");
        assert_eq!(parsed.skills.len(), 1);
        assert_eq!(parsed.skills[0].dir_name, "test-skill");
        assert_eq!(parsed.skills[0].name, "test-skill");
        assert!(parsed.skills[0].content.contains("name: test-skill"));
    }

    #[test]
    fn rejects_invalid_plugin_manifest() {
        let value = json!({ "$schema": PLUGIN_SCHEMA, "name": "Bad Name" });
        assert!(validate_manifest(&value).is_err());
    }

    #[test]
    fn rejects_path_traversal_entries() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("../plugin.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(parse_plugin_package(&bytes).is_err());
    }
}
