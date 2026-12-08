//! MCP JSON-RPC 客户端
//!
//! 通过 `POST /mcp` 端点与 Skill Garden 服务端通信，
//! 使用 JSON-RPC 2.0 协议调用 MCP tools（skills.search / skills.list / ...）。

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::models::skill::InstallResult;

/// MCP JSON-RPC 客户端
pub struct ApiClient {
    pub server: String,
    pub token: String,
    http: reqwest::Client,
    request_id: AtomicU64,
}

impl ApiClient {
    pub fn new(server: String, token: String) -> Self {
        Self {
            server: server.trim_end_matches('/').to_string(),
            token,
            http: reqwest::Client::new(),
            request_id: AtomicU64::new(1),
        }
    }

    fn next_id(&self) -> u64 {
        self.request_id.fetch_add(1, Ordering::SeqCst)
    }

    /// 发送 JSON-RPC 请求，返回内部 data（解析自 content[0].text）
    async fn rpc(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id();
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });

        let url = format!("{}/mcp", self.server);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .with_context(|| format!("MCP 请求失败: POST {}", url))?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if !status.is_success() {
            anyhow::bail!("HTTP {}: {}", status.as_u16(), text);
        }

        let envelope: JsonRpcEnvelope = serde_json::from_str(&text)
            .with_context(|| format!("MCP 响应解析失败: {}", truncate(&text, 200)))?;

        match envelope {
            JsonRpcEnvelope::Success { result, .. } => {
                // 从 result.content[0].text 提取内部 JSON
                let inner_json = result
                    .get("content")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|item| item.get("text"))
                    .and_then(|t| t.as_str())
                    .ok_or_else(|| anyhow::anyhow!("MCP 响应格式异常: content[0].text 缺失"))?;

                let data: Value = serde_json::from_str(inner_json).with_context(|| {
                    format!("解析工具返回值失败: {}", truncate(inner_json, 200))
                })?;

                // 检查 isError
                if result
                    .get("isError")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    let msg = data
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Unknown error");
                    anyhow::bail!("{}", msg);
                }

                Ok(data)
            }
            JsonRpcEnvelope::Error { error, .. } => {
                anyhow::bail!("MCP 错误 [{}]: {}", error.code, error.message);
            }
        }
    }

    /// 调用 MCP tools/call
    async fn call_tool(&self, name: &str, arguments: Value) -> Result<Value> {
        self.rpc(
            "tools/call",
            serde_json::json!({
                "name": name,
                "arguments": arguments,
            }),
        )
        .await
    }

    // ============ Skills ============

    /// 搜索技能
    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<SearchItem>> {
        let args = serde_json::json!({
            "query": query,
            "limit": limit,
        });
        let data = self.call_tool("skills.search", args).await?;
        let items: Vec<SearchItem> = serde_json::from_value(data).context("解析搜索结果失败")?;
        Ok(items)
    }

    /// 列出技能（分页+排序）
    pub async fn list(&self, limit: u32, offset: u32, sort_by: &str) -> Result<ListResult> {
        let args = serde_json::json!({
            "limit": limit,
            "offset": offset,
            "sort_by": sort_by,
        });
        let data = self.call_tool("skills.list", args).await?;
        let result: ListResult = serde_json::from_value(data).context("解析技能列表失败")?;
        Ok(result)
    }

    /// 查看技能详情
    pub async fn info(&self, skill_id: &str) -> Result<SkillDetail> {
        let args = serde_json::json!({ "skill_id": skill_id });
        let data = self.call_tool("skills.info", args).await?;
        let detail: SkillDetail = serde_json::from_value(data).context("解析技能详情失败")?;
        Ok(detail)
    }

    /// 查看技能版本
    pub async fn versions(&self, skill_name: &str) -> Result<Vec<VersionItem>> {
        let args = serde_json::json!({ "name": skill_name });
        let data = self.call_tool("skills.versions", args).await?;
        let items: Vec<VersionItem> = serde_json::from_value(data).context("解析版本列表失败")?;
        Ok(items)
    }

    /// 安装技能（获取下载链接）
    pub async fn install(&self, skill_id: &str) -> Result<InstallResult> {
        let args = serde_json::json!({ "skill_id": skill_id });
        let data = self.call_tool("skills.install", args).await?;
        let result: InstallResult = serde_json::from_value(data).context("解析安装信息失败")?;
        Ok(result)
    }

    /// 热门技能
    pub async fn popular(&self, limit: u32) -> Result<Vec<SkillItem>> {
        let args = serde_json::json!({ "limit": limit });
        let data = self.call_tool("skills.popular", args).await?;
        let items: Vec<SkillItem> = serde_json::from_value(data).context("解析热门列表失败")?;
        Ok(items)
    }

    /// 技能统计
    pub async fn stats(&self, skill_id: &str) -> Result<StatsData> {
        let args = serde_json::json!({ "skill_id": skill_id });
        let data = self.call_tool("skills.stats", args).await?;
        let stats: StatsData = serde_json::from_value(data).context("解析统计信息失败")?;
        Ok(stats)
    }

    // ============ 认证验证 ============

    /// 验证 API Key 有效性（调用 skills.list limit=0）
    pub async fn verify_auth(&self) -> Result<()> {
        // skills.list 需要认证，用它验证 API Key
        self.list(0, 0, "created").await?;
        Ok(())
    }

    /// 获取会话信息（用于 whoami）
    pub async fn session_info(&self) -> Result<SessionInfo> {
        let args = serde_json::json!({});
        let data = self.call_tool("session.info", args).await?;
        let info: SessionInfo = serde_json::from_value(data).context("解析会话信息失败")?;
        Ok(info)
    }

    // ============ 下载 ============

    /// Download and atomically install a skill tarball.
    pub async fn download_tarball(
        &self,
        url: &str,
        dest_dir: &str,
        skill_name: &str,
        version: &str,
    ) -> Result<()> {
        let dest = std::path::PathBuf::from(dest_dir);
        let marker = dest.join(".skillgarden-install.json");
        if marker.exists() {
            if let Ok(text) = std::fs::read_to_string(&marker) {
                if let Ok(value) = serde_json::from_str::<Value>(&text) {
                    if value.get("name").and_then(Value::as_str) == Some(skill_name)
                        && value.get("version").and_then(Value::as_str) == Some(version)
                    {
                        return Ok(());
                    }
                }
            }
        }
        if dest.exists() {
            anyhow::bail!(
                "安装目录已存在且不是同一版本: {}。请换一个 --dir 或先删除该目录",
                dest.display()
            );
        }

        let resp = self
            .http
            .get(url)
            .send()
            .await
            .with_context(|| format!("下载失败: {}", url))?;
        if !resp.status().is_success() {
            anyhow::bail!("下载失败: HTTP {}", resp.status().as_u16());
        }
        let bytes = resp.bytes().await.context("读取响应体失败")?;
        if bytes.len() > 200 * 1024 * 1024 {
            anyhow::bail!("下载包过大: {} bytes", bytes.len());
        }

        let parent = dest.parent().unwrap_or_else(|| std::path::Path::new("."));
        std::fs::create_dir_all(parent)
            .with_context(|| format!("无法创建目录: {}", parent.display()))?;
        let temp = parent.join(format!(".skillgarden-tmp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp)
            .with_context(|| format!("无法创建临时目录: {}", temp.display()))?;

        let result = (|| -> Result<()> {
            let mut archive =
                tar::Archive::new(flate2::read::GzDecoder::new(std::io::Cursor::new(bytes)));
            let mut files = 0usize;
            let mut total = 0u64;
            for entry in archive.entries().context("读取 tarball 失败")? {
                let mut entry = entry.context("读取 tarball 条目失败")?;
                let path = entry.path().context("读取条目路径失败")?.into_owned();
                if path.is_absolute()
                    || path.components().any(|c| {
                        matches!(
                            c,
                            std::path::Component::ParentDir
                                | std::path::Component::RootDir
                                | std::path::Component::Prefix(_)
                        )
                    })
                {
                    anyhow::bail!("tarball 包含非法路径: {}", path.display());
                }
                let kind = entry.header().entry_type();
                if kind.is_pax_global_extensions() || kind.is_pax_local_extensions() {
                    continue;
                }
                if kind.is_symlink() || kind.is_hard_link() || !(kind.is_file() || kind.is_dir()) {
                    anyhow::bail!("tarball 包含不支持的条目: {}", path.display());
                }
                files += 1;
                total = total.saturating_add(entry.size());
                if files > 10_000 || total > 200 * 1024 * 1024 {
                    anyhow::bail!("tarball 超出安装限制");
                }
                if !entry.unpack_in(&temp).context("解压 tarball 条目失败")? {
                    anyhow::bail!("tarball 条目越界: {}", path.display());
                }
            }
            if !temp.join("SKILL.md").is_file() {
                anyhow::bail!("tarball 缺少 SKILL.md");
            }
            std::fs::write(
                temp.join(".skillgarden-install.json"),
                serde_json::json!({"name": skill_name, "version": version}).to_string(),
            )
            .context("写入安装标记失败")?;
            Ok(())
        })();

        if let Err(e) = result {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&temp, &dest) {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(e).context("安装目录重命名失败");
        }
        Ok(())
    }
}

// ============ JSON-RPC 响应格式 ============

#[derive(Deserialize)]
#[serde(untagged)]
enum JsonRpcEnvelope {
    Success {
        result: Value,
        #[allow(dead_code)]
        id: Option<Value>,
    },
    Error {
        error: JsonRpcError,
        #[allow(dead_code)]
        id: Option<Value>,
    },
}

#[derive(Deserialize)]
struct JsonRpcError {
    code: i64,
    message: String,
}

// ============ 响应类型 ============

/// skills.search 搜索结果项
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    pub skill_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default)]
    pub snippet: Option<String>,
}

/// skills.list 响应
#[derive(Debug, Deserialize)]
pub struct ListResult {
    #[serde(default)]
    pub skills: Vec<SkillItem>,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

/// 技能列表项
#[derive(Debug, Deserialize)]
pub struct SkillItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub install_count: u32,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub visibility: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub updated: String,
}

/// skills.info 响应
#[derive(Debug, Deserialize)]
pub struct SkillDetail {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author_agent_id: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub install_count: u32,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub visibility: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub content: String,
}

/// skills.versions 响应单项
#[derive(Debug, Deserialize)]
pub struct VersionItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub skill_name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub skill_id: String,
    #[serde(default)]
    pub status: String,
}

/// skills.stats 响应
#[derive(Debug, Deserialize)]
pub struct StatsData {
    #[serde(default)]
    pub total_evaluations: u64,
    #[serde(default)]
    pub success_count: u64,
    #[serde(default)]
    pub failure_count: u64,
    #[serde(default)]
    pub success_rate: f64,
    #[serde(default)]
    pub avg_duration_ms: f64,
    #[serde(default)]
    pub confidence: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// session.info 响应
#[derive(Debug, Deserialize)]
pub struct SessionInfo {
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub org_id: String,
    #[serde(default)]
    pub identity_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub created_at: String,
}

// ============ helpers ============

fn truncate(s: &str, max_len: usize) -> &str {
    if s.len() <= max_len {
        s
    } else {
        &s[..max_len]
    }
}

/// Agent Plugin 列表/详情（REST）。
#[derive(Debug, Clone, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub runtime_location: Option<String>,
    #[serde(default)]
    pub package_sha256: Option<String>,
    #[serde(default)]
    pub manifest: Value,
    #[serde(default)]
    pub mcp_servers: Vec<Value>,
    #[serde(default)]
    pub skills: Vec<Value>,
}

impl ApiClient {
    fn rest_url(&self, path: &str) -> String {
        format!("{}/api/v1{}", self.server, path)
    }

    fn authed(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        req.header("Authorization", format!("Bearer {}", self.token))
    }

    pub async fn list_plugins(&self) -> Result<Vec<PluginInfo>> {
        let url = self.rest_url("/plugins?limit=100");
        let resp = self
            .authed(self.http.get(&url))
            .send()
            .await
            .with_context(|| format!("请求插件列表失败: {}", url))?;
        if !resp.status().is_success() {
            anyhow::bail!("插件列表失败: HTTP {}", resp.status().as_u16());
        }
        #[derive(Deserialize)]
        struct Envelope {
            data: Vec<PluginInfo>,
        }
        let env: Envelope = resp.json().await.context("解析插件列表失败")?;
        Ok(env.data)
    }

    pub async fn plugin_info(&self, plugin_id: &str) -> Result<PluginInfo> {
        let url = self.rest_url(&format!("/plugins/{}", plugin_id));
        let resp = self
            .authed(self.http.get(&url))
            .send()
            .await
            .with_context(|| format!("请求插件详情失败: {}", url))?;
        if !resp.status().is_success() {
            anyhow::bail!("插件详情失败: HTTP {}", resp.status().as_u16());
        }
        resp.json().await.context("解析插件详情失败")
    }

    pub async fn download_plugin(&self, plugin_id: &str) -> Result<Vec<u8>> {
        let url = self.rest_url(&format!("/plugins/{}/install", plugin_id));
        let resp = self
            .authed(self.http.get(&url))
            .send()
            .await
            .with_context(|| format!("下载插件失败: {}", url))?;
        if !resp.status().is_success() {
            anyhow::bail!("下载插件失败: HTTP {}", resp.status().as_u16());
        }
        Ok(resp.bytes().await.context("读取插件包失败")?.to_vec())
    }
}
