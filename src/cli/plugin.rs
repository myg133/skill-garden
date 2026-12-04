//! Agent Plugin client-side install and execution.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::client::{ApiClient, PluginInfo};
use super::config::{default_plugins_dir, CliConfig};

#[derive(Debug, Serialize, Deserialize)]
pub struct InstalledPlugin {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub sha256: Option<String>,
    pub root: String,
    pub data: String,
}

pub fn platform_tag() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin".to_string(),
        other => other.to_string(),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{}-{}", os, arch)
}

fn plugins_root(config_plugins_dir: Option<&str>) -> PathBuf {
    config_plugins_dir
        .map(PathBuf::from)
        .unwrap_or_else(default_plugins_dir)
}

fn safe_component(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '.' || ch == '_' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('.').trim_matches('-');
    if trimmed.is_empty() {
        "plugin".to_string()
    } else {
        trimmed.to_string()
    }
}

fn installed_root(base: &Path, info: &PluginInfo) -> PathBuf {
    let version = info.version.as_deref().unwrap_or("unversioned");
    base.join(safe_component(&info.name))
        .join(safe_component(version))
        .join("root")
}

fn data_root(base: &Path, info: &PluginInfo) -> PathBuf {
    base.join(safe_component(&info.name)).join("data")
}

fn metadata_root(base: &Path, info: &PluginInfo) -> PathBuf {
    base.join(safe_component(&info.name))
        .join(safe_component(
            info.version.as_deref().unwrap_or("unversioned"),
        ))
        .join("installed.json")
}

fn extract_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("插件包不是有效的 ZIP")?;
    std::fs::create_dir_all(dest)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        if name.starts_with('/') || name.split('/').any(|p| p == "..") || name.contains(':') {
            anyhow::bail!("插件包包含非法路径: {}", entry.name());
        }
        let target = dest.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        std::fs::write(&target, data)?;
        #[cfg(unix)]
        if entry.unix_mode().map(|m| m & 0o111 != 0).unwrap_or(false) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}

pub async fn list(client: &ApiClient) -> Result<()> {
    let plugins = client.list_plugins().await?;
    if plugins.is_empty() {
        println!("没有可用插件");
        return Ok(());
    }
    println!(
        "{:<24} {:<10} {:<16} {:<8} {}",
        "PLUGIN", "VERSION", "RUNTIME", "MCP", "SKILLS"
    );
    println!("{}", "-".repeat(78));
    for p in plugins {
        println!(
            "{:<24} {:<10} {:<16} {:<8} {}",
            p.name,
            p.version.as_deref().unwrap_or("-"),
            p.runtime_location.as_deref().unwrap_or("client"),
            p.mcp_servers.len(),
            p.skills.len()
        );
    }
    Ok(())
}

pub async fn info(client: &ApiClient, plugin_id: &str) -> Result<()> {
    let p = client.plugin_info(plugin_id).await?;
    println!("{} {}", p.name, p.version.as_deref().unwrap_or("-"));
    if let Some(desc) = &p.description {
        println!("{}", desc);
    }
    println!("ID:      {}", p.id);
    println!(
        "Runtime: {}",
        p.runtime_location.as_deref().unwrap_or("client")
    );
    println!("SHA256:  {}", p.package_sha256.as_deref().unwrap_or("-"));
    println!("Skills:  {}", p.skills.len());
    for server in &p.mcp_servers {
        println!(
            "MCP:     {} ({})",
            server.get("name").and_then(|v| v.as_str()).unwrap_or("?"),
            server.get("type").and_then(|v| v.as_str()).unwrap_or("?")
        );
    }
    Ok(())
}

pub async fn install(
    client: &ApiClient,
    plugin_id: &str,
    target_dir: Option<&str>,
    config_plugins_dir: Option<&str>,
) -> Result<()> {
    let info = client.plugin_info(plugin_id).await?;
    let bytes = client.download_plugin(plugin_id).await?;
    if let Some(expected) = &info.package_sha256 {
        let actual = hex::encode(Sha256::digest(&bytes));
        if &actual != expected {
            anyhow::bail!("插件包校验失败: expected {}, got {}", expected, actual);
        }
    }
    let base = target_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| plugins_root(config_plugins_dir));
    let root = installed_root(&base, &info);
    if root.exists() {
        std::fs::remove_dir_all(&root)
            .with_context(|| format!("清理旧插件失败: {}", root.display()))?;
    }
    extract_zip(&bytes, &root)?;
    let data = data_root(&base, &info);
    std::fs::create_dir_all(&data)?;
    let metadata = InstalledPlugin {
        id: info.id.clone(),
        name: info.name.clone(),
        version: info.version.clone(),
        sha256: info.package_sha256.clone(),
        root: root.to_string_lossy().to_string(),
        data: data.to_string_lossy().to_string(),
    };
    let meta_path = metadata_root(&base, &info);
    std::fs::create_dir_all(meta_path.parent().unwrap())?;
    std::fs::write(&meta_path, serde_json::to_vec_pretty(&metadata)?)?;
    println!(
        "已安装 {} {} 到 {}",
        info.name,
        info.version.as_deref().unwrap_or("-"),
        root.display()
    );
    println!("PLUGIN_DATA: {}", data.display());
    Ok(())
}

fn find_installed(base: &Path, plugin: &str) -> Result<InstalledPlugin> {
    if base.is_dir() {
        for entry in std::fs::read_dir(base)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            for version in std::fs::read_dir(entry.path())? {
                let version = version?;
                let meta = version.path().join("installed.json");
                if !meta.exists() {
                    continue;
                }
                let installed: InstalledPlugin = serde_json::from_slice(&std::fs::read(meta)?)
                    .context("读取 installed.json 失败")?;
                if installed.id == plugin || installed.name == plugin {
                    return Ok(installed);
                }
            }
        }
    }
    anyhow::bail!(
        "插件未安装: {}（先运行 skillgarden plugin install <id>）",
        plugin
    )
}

fn expand(value: &str, root: &str, data: &str) -> String {
    value
        .replace("${PLUGIN_ROOT}", root)
        .replace("${PLUGIN_DATA}", data)
}

fn command_for(program: &str) -> Command {
    #[cfg(windows)]
    {
        let lower = program.to_ascii_lowercase();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(program);
            return cmd;
        }
    }
    Command::new(program)
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

fn resolve_relative(root: &Path, value: &str) -> Result<PathBuf> {
    if value.starts_with('/')
        || value.starts_with('\\')
        || value.contains(':')
        || value.split('/').any(|p| p == "..")
    {
        anyhow::bail!("插件入口路径必须位于插件目录内: {}", value);
    }
    let root_abs = absolute_path(root);
    let rest = value.strip_prefix("./").unwrap_or(value);
    let direct = root.join(rest);
    if direct.exists() {
        let resolved = absolute_path(&direct);
        if resolved.starts_with(&root_abs) {
            return Ok(resolved);
        }
        anyhow::bail!("插件入口逃逸插件目录: {}", value);
    }
    let platform_rest = rest.strip_prefix("bin/").unwrap_or(rest);
    let platform = root.join("bin").join(platform_tag()).join(platform_rest);
    if platform.exists() {
        let resolved = absolute_path(&platform);
        if resolved.starts_with(&root_abs) {
            return Ok(resolved);
        }
        anyhow::bail!("插件入口逃逸插件目录: {}", value);
    }
    anyhow::bail!(
        "找不到可执行文件: {}（也尝试了 bin/{}）",
        value,
        platform_tag()
    )
}

pub async fn run(
    client: &ApiClient,
    plugin: &str,
    server: Option<&str>,
    config_plugins_dir: Option<&str>,
) -> Result<()> {
    let base = plugins_root(config_plugins_dir);
    let installed = match find_installed(&base, plugin) {
        Ok(v) => v,
        Err(_) => {
            install(client, plugin, None, config_plugins_dir).await?;
            find_installed(&base, plugin)?
        }
    };
    let root = PathBuf::from(&installed.root);
    let data = PathBuf::from(&installed.data);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("plugin.json"))?)?;
    let location = manifest
        .get("extensions")
        .and_then(|v| v.get("com.skillgarden").or_else(|| v.get("com.aionhive")))
        .and_then(|v| v.get("runtime"))
        .and_then(|v| v.get("location"))
        .and_then(|v| v.as_str())
        .unwrap_or("client");
    if location == "server" {
        anyhow::bail!("该插件声明 runtime.location=server，客户端不执行");
    }
    let mcp: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("mcp.json"))?)?;
    let servers = mcp
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .ok_or_else(|| anyhow::anyhow!("mcp.json 缺少 mcpServers"))?;
    let (name, config) = match server {
        Some(name) => servers
            .get(name)
            .map(|v| (name.to_string(), v))
            .ok_or_else(|| anyhow::anyhow!("MCP server 不存在: {}", name))?,
        None => servers
            .iter()
            .find(|(_, v)| v.get("type").and_then(|t| t.as_str()) == Some("stdio"))
            .map(|(k, v)| (k.clone(), v))
            .ok_or_else(|| anyhow::anyhow!("没有 stdio MCP server"))?,
    };
    if config.get("type").and_then(|v| v.as_str()) != Some("stdio") {
        anyhow::bail!("客户端 run 仅支持 stdio MCP");
    }
    let command = config
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("MCP command 缺失"))?;
    let root_str = root.to_string_lossy().to_string();
    let data_str = data.to_string_lossy().to_string();
    let program = if command.starts_with("./") {
        resolve_relative(&root, command)?
            .to_string_lossy()
            .to_string()
    } else {
        command.to_string()
    };
    let mut cmd = command_for(&program);
    if let Some(args) = config.get("args").and_then(|v| v.as_array()) {
        for arg in args {
            if let Some(arg) = arg.as_str() {
                cmd.arg(expand(arg, &root_str, &data_str));
            }
        }
    }
    if let Some(cwd) = config.get("cwd").and_then(|v| v.as_str()) {
        cmd.current_dir(expand(cwd, &root_str, &data_str));
    } else {
        cmd.current_dir(&root);
    }
    cmd.env("PLUGIN_ROOT", &root_str)
        .env("PLUGIN_DATA", &data_str);
    if let Some(env) = config.get("env").and_then(|v| v.as_object()) {
        for (key, value) in env {
            if let Some(value) = value.as_str() {
                cmd.env(key, expand(value, &root_str, &data_str));
            }
        }
    }
    println!("启动 MCP server '{}' (PLUGIN_ROOT={})", name, root_str);
    let status = cmd.status().context("启动插件进程失败")?;
    std::process::exit(status.code().unwrap_or(1));
}

pub fn exec(plugin: &str, args: &[String], config_plugins_dir: Option<&str>) -> Result<()> {
    let base = plugins_root(config_plugins_dir);
    let installed = find_installed(&base, plugin)?;
    let root = PathBuf::from(&installed.root);
    let data = PathBuf::from(&installed.data);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("plugin.json"))?)?;
    let runtime = manifest
        .get("extensions")
        .and_then(|v| v.get("com.skillgarden").or_else(|| v.get("com.aionhive")))
        .and_then(|v| v.get("runtime"));
    let root_str = root.to_string_lossy().to_string();
    let data_str = data.to_string_lossy().to_string();
    let entry = runtime
        .and_then(|v| v.get("entrypoint"))
        .and_then(|v| v.as_str())
        .map(|v| expand(v, &root_str, &data_str));
    let program = if let Some(entry) = entry {
        resolve_relative(&root, &entry)?
            .to_string_lossy()
            .to_string()
    } else {
        let dir = root.join("bin").join(platform_tag());
        let mut found = None;
        if dir.is_dir() {
            for entry in std::fs::read_dir(&dir)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    found = Some(entry.path());
                    break;
                }
            }
        }
        found
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "未找到 runtime.entrypoint 或 bin/{}/ 可执行文件",
                    platform_tag()
                )
            })?
            .to_string_lossy()
            .to_string()
    };
    let mut cmd = command_for(&program);
    cmd.args(args)
        .current_dir(&root)
        .env("PLUGIN_ROOT", &root_str)
        .env("PLUGIN_DATA", &data_str);
    let status = cmd.status().context("执行插件 CLI 失败")?;
    std::process::exit(status.code().unwrap_or(1));
}

pub fn resolve_config_dir(config: &CliConfig) -> Option<&str> {
    config.plugins_dir.as_deref()
}
