//! JWT Authentication

use axum::{async_trait, extract::FromRequestParts, http::request::Parts};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};
use uuid::Uuid;

use super::error::ApiError;
use crate::api::http_state::AppRouterState;
use crate::services::admin::{ApiKeyService, IdentityService};
use crate::utils::RateLimiter;

/// API Key scope：读取 Skill（list/info/stats/files/versions/tags/remote/my-skills/marketplace）
pub const SCOPE_SKILLS_READ: &str = "skills:read";
/// API Key scope：写入 Skill（create/update/delete/upload/review/publish/rollback/
/// marketplace 作者动作/分组关联/GitLab 同步及管理端 Skill、市场操作）
pub const SCOPE_SKILLS_WRITE: &str = "skills:write";
/// API Key scope：执行工具（tools.list/execute/platform.execute）
pub const SCOPE_TOOLS_EXECUTE: &str = "tools:execute";

static JWT_SECRET: OnceLock<String> = OnceLock::new();

fn get_jwt_secret() -> &'static str {
    JWT_SECRET.get_or_init(|| {
        match std::env::var("SKILLGARDEN_JWT_SECRET") {
            Ok(secret) if !secret.is_empty() => secret,
            _ => {
                // 生产环境未设置密钥时使用随机密钥 + 告警日志
                // 注意：随机密钥意味着服务重启后所有旧 token 失效
                let fallback = format!("auto_generated_{}", Uuid::new_v4());
                tracing::error!(
                    "SKILLGARDEN_JWT_SECRET 未设置！已生成随机密钥。生产环境请务必通过环境变量配置固定密钥，否则每次重启后所有 JWT token 将失效。"
                );
                fallback
            }
        }
    })
}

fn get_jwt_expiry_hours() -> i64 {
    std::env::var("SKILLGARDEN_JWT_EXPIRY_HOURS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24)
}

/// 认证来源，区分 JWT 的签发途径
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthSource {
    /// 用户/管理员直接登录（subject = identity_id UUID）
    UserLogin,
    /// Admin 登录
    AdminLogin,
    /// 通过 API Key 注册的 Agent（subject = agent_id UUID）
    RegisteredAgent,
    /// 旧的 agent（subject = agent_id string，向后兼容）
    LegacyAgent,
}

impl Default for AuthSource {
    fn default() -> Self {
        AuthSource::LegacyAgent
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub subject: String,
    pub roles: Vec<String>,
    pub scope: Vec<String>,
    /// 归属 identity 的 UUID（新字段，旧 token 默认为空）
    #[serde(default)]
    pub identity_id: String,
    /// 认证来源
    #[serde(default)]
    pub auth_source: AuthSource,
    /// Agent 调用时携带的自定义名称
    #[serde(default)]
    pub agent_name: Option<String>,
    pub exp: i64,
    pub iat: i64,
}

#[derive(Debug, Clone)]
pub struct AgentContext {
    pub subject: String,
    pub roles: Vec<String>,
    pub scope: Vec<String>,
    /// 归属的 identity UUID（从 JWT claims 解析）
    pub identity_id: Option<Uuid>,
    /// 调用方 agent 的 UUID（仅 RegisteredAgent 来源时有值）
    pub agent_id: Option<Uuid>,
    /// 当前 MCP session UUID（MCP 连接时自动创建）
    pub session_id: Option<Uuid>,
    /// API key 关联的组织 UUID（API key 认证时自动填充）
    pub org_id: Option<Uuid>,
    /// API key 绑定的租户 UUID（API key 认证时自动填充）。
    /// 用它写入的资源（技能/团队等）默认落在该租户，避免按「用户第一个租户」猜测。
    pub tenant_id: Option<Uuid>,
    /// 本次请求使用的 API key UUID（用于审计追踪）
    pub api_key_id: Option<Uuid>,
    /// 认证来源
    pub auth_source: AuthSource,
    /// Agent 名称
    pub agent_name: Option<String>,
    /// 原始 API key 明文（仅 HTTP/SSE 模式下 API key 认证时填充，
    /// 用于在 cli.setup 等场景生成 config.toml。stdio 模式下此字段为空。）
    pub raw_api_key: Option<String>,
    /// API Key 授予的 scopes；空 = 兼容旧 Key，允许全部操作。
    /// JWT 用户登录时为空且 `api_key_id` 为 None，不受 scope 限制。
    pub api_key_scopes: Vec<String>,
    /// API Key 每分钟请求上限；0 = 不限制。JWT 用户为 0 且不计数。
    pub api_key_rate_limit: u32,
}

pub struct JwtAuth;

impl AgentContext {
    pub fn new(subject: String) -> Self {
        Self {
            subject,
            roles: vec![],
            scope: vec![],
            identity_id: None,
            agent_id: None,
            session_id: None,
            org_id: None,
            tenant_id: None,
            api_key_id: None,
            auth_source: AuthSource::LegacyAgent,
            agent_name: None,
            raw_api_key: None,
            api_key_scopes: vec![],
            api_key_rate_limit: 0,
        }
    }

    pub fn from_claims(claims: Claims) -> Self {
        let identity_id = if claims.identity_id.is_empty() {
            None
        } else {
            Uuid::parse_str(&claims.identity_id).ok()
        };

        let agent_id = if claims.auth_source == AuthSource::RegisteredAgent {
            Uuid::parse_str(&claims.subject).ok()
        } else {
            None
        };

        Self {
            subject: claims.subject,
            roles: claims.roles,
            scope: claims.scope,
            identity_id,
            agent_id,
            session_id: None,
            org_id: None,
            tenant_id: None,
            api_key_id: None,
            auth_source: claims.auth_source,
            agent_name: claims.agent_name,
            raw_api_key: None,
            api_key_scopes: vec![],
            api_key_rate_limit: 0,
        }
    }

    /// 当前上下文是否具备指定 scope。
    ///
    /// - JWT 用户（`api_key_id` 为 None）不受 API Key scope 限制；
    /// - 空 scopes 的旧 API Key 保持全部允许。
    pub fn has_scope(&self, scope: &str) -> bool {
        self.api_key_id.is_none()
            || self.api_key_scopes.is_empty()
            || self.api_key_scopes.iter().any(|s| s == scope)
    }

    /// 校验 scope，缺失时返回 403 并明确指出所需 scope。
    pub fn require_scope(&self, scope: &str) -> Result<(), ApiError> {
        if self.has_scope(scope) {
            Ok(())
        } else {
            Err(ApiError::Forbidden(format!(
                "API key is missing required scope: {}",
                scope
            )))
        }
    }

    pub fn require_identity(&self) -> Result<Uuid, ApiError> {
        self.identity_id
            .ok_or_else(|| ApiError::Unauthorized("Identity not found in token".to_string()))
    }

    pub fn with_roles(mut self, roles: Vec<String>) -> Self {
        self.roles = roles;
        self
    }

    pub fn with_scope(mut self, scope: Vec<String>) -> Self {
        self.scope = scope;
        self
    }
}

pub fn generate_token(subject: &str, roles: &[&str], scope: &[&str]) -> Result<String, ApiError> {
    let now = Utc::now();
    let exp = now + Duration::hours(get_jwt_expiry_hours());

    let claims = Claims {
        subject: subject.to_string(),
        roles: roles.iter().map(|s| s.to_string()).collect(),
        scope: scope.iter().map(|s| s.to_string()).collect(),
        identity_id: String::new(),
        auth_source: AuthSource::default(),
        agent_name: None,
        exp: exp.timestamp(),
        iat: now.timestamp(),
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(get_jwt_secret().as_bytes()),
    )
    .map_err(|e| ApiError::InternalError(format!("Failed to generate token: {}", e)))
}

/// 生成管理员/用户登录 Token
/// Phase 2: JWT 瘦身 - 不再通过 roles 携带权限信息，统一走 PermissionService
pub fn generate_identity_token(
    identity_id: Uuid,
    roles: &[&str],
    scope: &[&str],
) -> Result<String, ApiError> {
    let now = Utc::now();
    let exp = now + Duration::hours(get_jwt_expiry_hours());

    // Phase 2: 始终使用 UserLogin，不再区分 AdminLogin/UserLogin
    // 权限判断统一走 PermissionService::has_permission()
    let auth_source = AuthSource::UserLogin;

    let claims = Claims {
        subject: identity_id.to_string(),
        roles: roles.iter().map(|s| s.to_string()).collect(),
        scope: scope.iter().map(|s| s.to_string()).collect(),
        identity_id: identity_id.to_string(),
        auth_source,
        agent_name: None,
        exp: exp.timestamp(),
        iat: now.timestamp(),
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(get_jwt_secret().as_bytes()),
    )
    .map_err(|e| ApiError::InternalError(format!("Failed to generate token: {}", e)))
}

pub fn verify_token(token: &str) -> Result<Claims, ApiError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(get_jwt_secret().as_bytes()),
        &Validation::default(),
    )
    .map(|data| data.claims)
    .map_err(|e| ApiError::Unauthorized(format!("Invalid token: {}", e)))
}

/// Generate a short-lived token for password reset / email verification
pub fn generate_short_lived_token(
    subject: &str,
    purpose: &str,
    minutes: i64,
) -> Result<String, ApiError> {
    let now = Utc::now();
    let exp = now + Duration::minutes(minutes);

    let claims = Claims {
        subject: subject.to_string(),
        roles: vec![purpose.to_string()],
        scope: vec![],
        identity_id: String::new(),
        auth_source: AuthSource::default(),
        agent_name: None,
        exp: exp.timestamp(),
        iat: now.timestamp(),
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(get_jwt_secret().as_bytes()),
    )
    .map_err(|e| ApiError::InternalError(format!("Failed to generate token: {}", e)))
}

/// Verify a short-lived token and check the purpose role
pub fn verify_purpose_token(token: &str, purpose: &str) -> Result<String, ApiError> {
    let claims = verify_token(token)?;
    if !claims.roles.iter().any(|r| r == purpose) {
        return Err(ApiError::Unauthorized("Invalid token purpose".to_string()));
    }
    Ok(claims.subject)
}

/// Hash a token string for storage (SHA-256)
pub fn hash_token(token: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

/// 判断一个 Bearer token 是否看起来像 API key（sk_ 前缀）
pub fn is_api_key_format(token: &str) -> bool {
    token.starts_with("sk_")
}

/// 从 Identity 信息直接构建 AgentContext（仅 API Key 验证，无需 Agent 注册/JWT）
pub fn agent_context_from_identity(
    identity_id: Uuid,
    identity_name: &str,
    session_id: Option<Uuid>,
    org_id: Option<Uuid>,
    tenant_id: Option<Uuid>,
    api_key_id: Option<Uuid>,
    raw_api_key: Option<String>,
    api_key_scopes: Vec<String>,
    api_key_rate_limit: u32,
) -> AgentContext {
    AgentContext {
        subject: identity_id.to_string(),
        roles: vec![],
        scope: vec![],
        identity_id: Some(identity_id),
        agent_id: None,
        session_id,
        org_id,
        tenant_id,
        api_key_id,
        auth_source: AuthSource::RegisteredAgent,
        agent_name: Some(identity_name.to_string()),
        raw_api_key,
        api_key_scopes,
        api_key_rate_limit,
    }
}

/// 校验 API Key 明文并构建 AgentContext（含 scopes 与 rate_limit）。
pub async fn resolve_api_key_context(
    api_key: &ApiKeyService,
    identity: &IdentityService,
    raw_key: &str,
) -> Result<AgentContext, String> {
    // 1. Validate API key（含过期时间校验）
    let key_record = api_key
        .validate(raw_key)
        .await
        .map_err(|e| {
            tracing::warn!("API key validation failed: {}", e);
            format!("API key validation error: {}", e)
        })?
        .ok_or_else(|| {
            tracing::warn!("API key not found, disabled, revoked, or expired");
            "Invalid, disabled, revoked, or expired API Key".to_string()
        })?;

    let identity_id = key_record.identity_id;

    // 2. Look up identity name
    let identity_record = identity
        .get(identity_id)
        .await
        .map_err(|e| {
            tracing::warn!("Identity lookup error for {}: {}", identity_id, e);
            format!("Identity lookup error: {}", e)
        })?
        .ok_or_else(|| {
            tracing::warn!("Identity not found: {}", identity_id);
            "Identity not found".to_string()
        })?;

    let identity_name = identity_record
        .display_name
        .unwrap_or_else(|| identity_record.name);

    // 3. Update API key last_used_at
    let _ = api_key.mark_used(key_record.id).await;

    // 4. Build context（rate_limit 为负值按不限制处理）
    Ok(agent_context_from_identity(
        identity_id,
        &identity_name,
        None,
        key_record.organization_id,
        key_record.tenant_id,
        Some(key_record.id),
        Some(raw_key.to_string()),
        key_record.scopes,
        u32::try_from(key_record.rate_limit).unwrap_or(0),
    ))
}

/// API Key 每分钟限流；`api_key_rate_limit == 0` 表示不限制，JWT 上下文不计数。
pub async fn enforce_api_key_rate_limit(
    limiter: &RateLimiter,
    ctx: &AgentContext,
) -> Result<(), ApiError> {
    let Some(key_id) = ctx.api_key_id else {
        return Ok(());
    };
    if ctx.api_key_rate_limit == 0 {
        return Ok(());
    }
    if !limiter
        .check_with_limit(&key_id.to_string(), ctx.api_key_rate_limit, 60)
        .await
    {
        return Err(ApiError::TooManyRequests(format!(
            "API key rate limit exceeded: {} requests/minute",
            ctx.api_key_rate_limit
        )));
    }
    Ok(())
}

#[async_trait]
impl FromRequestParts<Arc<AppRouterState>> for AgentContext {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppRouterState>,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get("Authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| ApiError::Unauthorized("Missing Authorization header".to_string()))?;

        if !auth_header.starts_with("Bearer ") {
            return Err(ApiError::Unauthorized(
                "Invalid Authorization header format".to_string(),
            ));
        }

        let token = &auth_header[7..];

        if is_api_key_format(token) {
            let ctx = resolve_api_key_context(&state.api_key, &state.identity, token)
                .await
                .map_err(ApiError::Unauthorized)?;
            enforce_api_key_rate_limit(&state.api_key_rate_limiter, &ctx).await?;
            return Ok(ctx);
        }

        let claims = verify_token(token)?;
        Ok(AgentContext::from_claims(claims))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_and_verify_token() {
        let token = generate_token("user-1", &["admin"], &["read"]).unwrap();
        let claims = verify_token(&token).unwrap();
        assert_eq!(claims.subject, "user-1");
        assert_eq!(claims.roles, vec!["admin"]);
        assert_eq!(claims.scope, vec!["read"]);
    }

    #[test]
    fn test_identity_token() {
        let identity_id = Uuid::new_v4();
        let token = generate_identity_token(identity_id, &["admin"], &[]).unwrap();
        let claims = verify_token(&token).unwrap();
        let ctx = AgentContext::from_claims(claims);

        assert_eq!(ctx.identity_id, Some(identity_id));
        // Phase 2 起身份 token 统一使用 UserLogin，权限判定走 PermissionService。
        assert_eq!(ctx.auth_source, AuthSource::UserLogin);
        assert_eq!(ctx.agent_id, None);
    }

    #[test]
    fn test_invalid_token() {
        let result = verify_token("invalid_token");
        assert!(result.is_err());
    }

    #[test]
    fn test_agent_context_builder() {
        let ctx = AgentContext::new("user-1".to_string())
            .with_roles(vec!["admin".to_string()])
            .with_scope(vec!["write".to_string()]);
        assert_eq!(ctx.subject, "user-1");
        assert_eq!(ctx.roles, vec!["admin"]);
        assert_eq!(ctx.scope, vec!["write"]);
        assert_eq!(ctx.identity_id, None);
    }

    #[test]
    fn test_require_identity() {
        let ctx_no_identity = AgentContext::new("user-1".to_string());
        assert!(ctx_no_identity.require_identity().is_err());

        let ctx_with_identity = AgentContext {
            identity_id: Some(Uuid::new_v4()),
            ..AgentContext::new("user-1".to_string())
        };
        assert!(ctx_with_identity.require_identity().is_ok());
    }

    #[test]
    fn test_token_hash() {
        let hash1 = hash_token("test-token-123");
        let hash2 = hash_token("test-token-123");
        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 64); // SHA-256 hex = 64 chars
    }

    #[test]
    fn test_api_key_scope_enforcement() {
        let mut ctx = AgentContext::new("identity".to_string());
        ctx.api_key_id = Some(Uuid::new_v4());
        ctx.api_key_scopes = vec![SCOPE_SKILLS_READ.to_string()];

        assert!(ctx.require_scope(SCOPE_SKILLS_READ).is_ok());
        let err = ctx.require_scope(SCOPE_SKILLS_WRITE).unwrap_err();
        assert!(err.to_string().contains(SCOPE_SKILLS_WRITE));

        // 空 scopes 的旧 Key 兼容：全部允许
        ctx.api_key_scopes.clear();
        assert!(ctx.require_scope(SCOPE_TOOLS_EXECUTE).is_ok());

        // JWT 用户（无 api_key_id）不受 scope 限制
        ctx.api_key_id = None;
        ctx.api_key_scopes = vec![SCOPE_SKILLS_READ.to_string()];
        assert!(ctx.require_scope(SCOPE_SKILLS_WRITE).is_ok());
    }

    #[test]
    fn test_api_key_scope_exact_match() {
        let mut ctx = AgentContext::new("identity".to_string());
        ctx.api_key_id = Some(Uuid::new_v4());
        ctx.api_key_scopes = vec![SCOPE_SKILLS_WRITE.to_string()];

        // 精确匹配：`skills:write` 不隐含 `skills:read`，也拒绝前缀/超集写法
        assert!(ctx.require_scope(SCOPE_SKILLS_WRITE).is_ok());
        assert!(ctx.require_scope(SCOPE_SKILLS_READ).is_err());
        assert!(ctx.require_scope("skills:writ").is_err());
        assert!(ctx.require_scope("skills:write:all").is_err());
    }

    #[test]
    fn test_legacy_token_backward_compat() {
        // Old-style token without identity_id/auth_source should still work
        let token = generate_token("old-agent", &[], &[]).unwrap();
        let claims = verify_token(&token).unwrap();
        let ctx = AgentContext::from_claims(claims);

        assert_eq!(ctx.subject, "old-agent");
        assert_eq!(ctx.identity_id, None);
        assert_eq!(ctx.agent_id, None);
    }
}
