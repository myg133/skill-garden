//! Tenant-scoped SSO entry points (OIDC, generic OAuth2, SAML 2.0 SP).

use axum::{
    extract::{Form, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};

/// Percent-encode everything except RFC 3986 unreserved characters
/// (ALPHA / DIGIT / "-" / "." / "_" / "~").
///
/// `NON_ALPHANUMERIC` also encodes `-` and `.`, which some identity providers
/// (Feishu) compare literally against the registered redirect_uri and then
/// reject with error 20029. Encoding unreserved bytes is legal but needlessly
/// hostile, so keep them intact.
const QUERY_VALUE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'/')
    .add(b':')
    .add(b';')
    .add(b'=')
    .add(b'&')
    .add(b'+')
    .add(b'$')
    .add(b',')
    .add(b'%')
    .add(b'@')
    .add(b'[')
    .add(b']')
    .add(b'\\')
    .add(b'^')
    .add(b'|');
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use uuid::Uuid;

use super::helpers::ApiState;
use crate::db::repositories::{SsoAuthState, SsoStateRepository};
use crate::models::identity::{Identity, IdentityStatus, IdentityType, NewIdentity};
use crate::models::tenant::Tenant;

const STATE_TTL_SECS: i64 = 600;

fn bad(message: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"error": message.into()})),
    )
        .into_response()
}

fn redirect(location: String) -> Response {
    (StatusCode::FOUND, [(header::LOCATION, location)]).into_response()
}

fn config_str<'a>(config: &'a Value, key: &str) -> Option<&'a str> {
    config
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Unwrap a configured response envelope, e.g. Feishu returns
/// `{"code":0,"msg":"success","data":{...}}` instead of flat claims.
/// Supports dot paths ("data.user"); missing segments leave the value untouched.
fn unwrap_path(value: Value, path: &str) -> Value {
    let mut current = value;
    for segment in path.split('.').filter(|s| !s.is_empty()) {
        match current.get(segment) {
            Some(inner) => current = inner.clone(),
            None => return current,
        }
    }
    current
}

fn public_base(headers: &HeaderMap) -> String {
    if let Ok(base) = std::env::var("SKILLGARDEN_PUBLIC_URL") {
        if !base.trim().is_empty() {
            return base.trim_end_matches('/').to_string();
        }
    }
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8080");
    format!("{proto}://{host}")
}

fn safe_redirect(value: Option<&str>) -> String {
    match value.map(str::trim) {
        Some(v) if v.starts_with('/') && !v.starts_with("//") => v.to_string(),
        _ => "/".to_string(),
    }
}

fn append_query(base: &str, key: &str, value: &str) -> String {
    let encoded = utf8_percent_encode(value, QUERY_VALUE).to_string();
    let (path, fragment) = match base.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (base, None),
    };
    let separator = if path.contains('?') { '&' } else { '?' };
    let mut out = format!("{path}{separator}{key}={encoded}");
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

async fn tenant_by_slug(state: &ApiState, slug: &str) -> Result<Tenant, Response> {
    state
        .tenant
        .get_by_slug(slug)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response()
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "tenant not found"})),
            )
                .into_response()
        })
}

async fn provider_config(
    state: &ApiState,
    tenant: &Tenant,
    provider: &str,
) -> Result<(Value, String), Response> {
    let row = state
        .idp
        .get_enabled(tenant.id, provider)
        .await
        .ok_or_else(|| bad(format!("{provider} is not enabled for this tenant")))?;
    let secret = state
        .idp
        .decrypted_secret(tenant.id, provider)
        .await
        .unwrap_or_default();
    Ok((row.config, secret))
}

async fn discover(config: &Value) -> Result<Value, String> {
    let mut meta = config.clone();
    let has_authorize = config_str(config, "authorization_endpoint").is_some();
    let has_token = config_str(config, "token_endpoint").is_some();
    if has_authorize && has_token {
        return Ok(meta);
    }
    let issuer = config_str(config, "issuer")
        .ok_or("issuer or authorization_endpoint/token_endpoint is required")?;
    let url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    let discovery: Value = reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("OIDC discovery failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("OIDC discovery failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("OIDC discovery response invalid: {e}"))?;
    if let Some(obj) = discovery.as_object() {
        for (k, v) in obj {
            meta[k] = v.clone();
        }
    }
    Ok(meta)
}

async fn create_state(
    state: &ApiState,
    tenant: &Tenant,
    provider: &str,
    verifier: Option<&str>,
    nonce: Option<&str>,
    redirect_to: &str,
) -> Result<String, String> {
    let key = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    SsoStateRepository::new(state.agent_repo.pool().clone())
        .create(
            &key,
            tenant.id,
            provider,
            verifier,
            nonce,
            Some(redirect_to),
            STATE_TTL_SECS,
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(key)
}

async fn take_state(state: &ApiState, key: &str) -> Result<SsoAuthState, Response> {
    SsoStateRepository::new(state.agent_repo.pool().clone())
        .take(key)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response()
        })?
        .ok_or_else(|| bad("invalid or expired SSO state"))
}

pub async fn list_providers(
    State(state): State<ApiState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let slug = query.get("tenant").map(String::as_str).unwrap_or("default");
    let Ok(tenant) = tenant_by_slug(&state, slug).await else {
        return Json(json!({"providers": []})).into_response();
    };
    let rows = state.idp.list_public(tenant.id).await.unwrap_or_default();
    let providers: Vec<Value> = rows
        .into_iter()
        .filter(|r| r.get("enabled").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|r| {
            let provider = r.get("provider")?.as_str()?.to_string();
            if !matches!(provider.as_str(), "oidc" | "oauth2" | "saml") {
                return None;
            }
            let config = r.get("config").cloned().unwrap_or(Value::Null);
            let name = config_str(&config, "display_name")
                .unwrap_or(&provider)
                .to_string();
            Some(json!({"provider": provider, "display_name": name}))
        })
        .collect();
    Json(json!({"providers": providers})).into_response()
}

pub async fn oidc_start(
    State(state): State<ApiState>,
    Path(provider): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !matches!(provider.as_str(), "oidc" | "oauth2") {
        return bad("unsupported provider");
    }
    let tenant_slug = query.get("tenant").map(String::as_str).unwrap_or("default");
    let tenant = match tenant_by_slug(&state, tenant_slug).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let (config, client_secret) = match provider_config(&state, &tenant, &provider).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let meta = match discover(&config).await {
        Ok(v) => v,
        Err(e) => return bad(e),
    };
    let Some(authorize) = config_str(&meta, "authorization_endpoint") else {
        return bad("authorization_endpoint is not configured");
    };
    let Some(client_id) = config_str(&config, "client_id") else {
        return bad("client_id is not configured");
    };
    let redirect_uri = config_str(&config, "redirect_uri")
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "{}/api/v1/auth/sso/{}/callback",
                public_base(&headers),
                provider
            )
        });
    let redirect_to = safe_redirect(query.get("redirect_to").map(String::as_str));
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let nonce = Uuid::new_v4().simple().to_string();
    let sso_state = match create_state(
        &state,
        &tenant,
        &provider,
        Some(&verifier),
        Some(&nonce),
        &redirect_to,
    )
    .await
    {
        Ok(s) => s,
        Err(e) => return bad(e),
    };
    let scope = config_str(&config, "scopes")
        .map(str::to_string)
        .unwrap_or_else(|| {
            if provider == "oidc" {
                "openid email profile".to_string()
            } else {
                "email profile".to_string()
            }
        });
    let mut params = vec![
        ("response_type", "code".to_string()),
        ("client_id", client_id.to_string()),
        ("redirect_uri", redirect_uri),
        ("scope", scope),
        ("state", sso_state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256".to_string()),
    ];
    if provider == "oidc" {
        params.push(("nonce", nonce));
    }
    let query_string = params
        .iter()
        .map(|(k, v)| format!("{}={}", k, utf8_percent_encode(v, QUERY_VALUE)))
        .collect::<Vec<_>>()
        .join("&");
    let sep = if authorize.contains('?') { '&' } else { '?' };
    let _ = client_secret;
    redirect(format!("{authorize}{sep}{query_string}"))
}

async fn verify_id_token(
    token: &str,
    meta: &Value,
    client_id: &str,
    issuer: Option<&str>,
    expected_nonce: Option<&str>,
) -> Result<Value, String> {
    let mut parts = token.split('.');
    let header_b64 = parts.next().ok_or("invalid ID token")?;
    let payload_b64 = parts.next().ok_or("invalid ID token")?;
    let _sig = parts.next().ok_or("invalid ID token")?;
    let header: Value = serde_json::from_slice(
        &URL_SAFE_NO_PAD
            .decode(header_b64)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let alg_str = header
        .get("alg")
        .and_then(Value::as_str)
        .ok_or("ID token has no alg")?;
    let alg = match alg_str {
        "RS256" => Algorithm::RS256,
        "RS384" => Algorithm::RS384,
        "RS512" => Algorithm::RS512,
        "ES256" => Algorithm::ES256,
        "ES384" => Algorithm::ES384,
        "EdDSA" => Algorithm::EdDSA,
        _ => return Err(format!("unsupported ID token algorithm {alg_str}")),
    };
    let jwks_uri = config_str(meta, "jwks_uri")
        .map(str::to_string)
        .or_else(|| issuer.map(|i| format!("{}/.well-known/jwks.json", i.trim_end_matches('/'))))
        .ok_or("jwks_uri is required to verify ID tokens")?;
    let jwks: Value = reqwest::Client::new()
        .get(&jwks_uri)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("JWKS fetch failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("JWKS fetch failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("JWKS response invalid: {e}"))?;
    let kid = header.get("kid").and_then(Value::as_str);
    let key_value = jwks
        .get("keys")
        .and_then(Value::as_array)
        .and_then(|keys| {
            keys.iter()
                .find(|k| match (kid, k.get("kid").and_then(Value::as_str)) {
                    (Some(want), Some(have)) => want == have,
                    (None, _) => true,
                    _ => false,
                })
        })
        .ok_or("matching JWKS key not found")?;
    let jwk: jsonwebtoken::jwk::Jwk =
        serde_json::from_value(key_value.clone()).map_err(|e| e.to_string())?;
    let key = DecodingKey::from_jwk(&jwk).map_err(|e| e.to_string())?;
    let mut validation = Validation::new(alg);
    validation.set_audience(&[client_id]);
    validation.leeway = 60;
    if let Some(iss) = issuer {
        validation.set_issuer(&[iss]);
    }
    let data = decode::<Value>(token, &key, &validation)
        .map_err(|e| format!("ID token verification failed: {e}"))?;
    if let Some(expected) = expected_nonce {
        if data.claims.get("nonce").and_then(Value::as_str) != Some(expected) {
            return Err("ID token nonce mismatch".to_string());
        }
    }
    let _ = payload_b64;
    Ok(data.claims)
}

async fn provision_identity(
    state: &ApiState,
    tenant: &Tenant,
    provider: &str,
    external_id: &str,
    email: Option<&str>,
    name: Option<&str>,
    username: Option<&str>,
) -> Result<Identity, String> {
    if let Some(mapping) = state.idp.mapping(tenant.id, provider, "user", external_id).await {
        if let Some(identity) = state
            .identity
            .get(mapping.local_id)
            .await
            .map_err(|e| e.to_string())?
        {
            return Ok(identity);
        }
    }
    let existing = if let Some(email) = email {
        state
            .identity
            .get_by_email(email)
            .await
            .map_err(|e| e.to_string())?
    } else {
        None
    };
    if let Some(existing) = &existing {
        let tenant_roles = state
            .tenant_role_assignment
            .find_by_identity_and_tenant(existing.id, tenant.id)
            .await
            .map_err(|e| e.to_string())?;
        let org_tenants = crate::db::repositories::OrgMembershipRepository::new(
            state.agent_repo.pool().clone(),
        )
        .list_user_tenant_ids(existing.id)
        .await
        .unwrap_or_default();
        if tenant_roles.is_empty() && !org_tenants.contains(&tenant.id) {
            return Err(
                "email is already registered to another tenant; provision this user through SCIM or an explicit role assignment"
                    .to_string(),
            );
        }
    }
    let identity = if let Some(identity) = existing {
        identity
    } else {
        let base_username = username
            .map(str::to_string)
            .or_else(|| email.map(str::to_string))
            .unwrap_or_else(|| {
                format!(
                    "sso_{}",
                    external_id
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .take(48)
                        .collect::<String>()
                )
            });
        let resolved = match state
            .identity
            .get_by_username(&base_username)
            .await
            .map_err(|e| e.to_string())?
        {
            Some(_) => format!(
                "{}_{}",
                base_username,
                &Uuid::new_v4().simple().to_string()[..8]
            ),
            None => base_username,
        };
        state
            .identity
            .create(NewIdentity {
                identity_type: IdentityType::User,
                name: name.unwrap_or(&resolved).to_string(),
                external_id: Some(external_id.to_string()),
                username: Some(resolved),
                display_name: name.map(str::to_string),
                email: email.map(str::to_string),
                avatar_url: None,
                password_hash: None,
                metadata: None,
            })
            .await
            .map_err(|e| e.to_string())?
    };
    let _ = state
        .tenant_role_assignment
        .assign(identity.id, tenant.id, "member", None)
        .await;
    let _ = state
        .system_role_assignment
        .assign(identity.id, "skill_user", None)
        .await;
    state
        .idp
        .upsert_mapping(tenant.id, provider, "user", external_id, identity.id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(identity)
}

async fn finish_login(identity: &Identity, redirect_to: &str) -> Response {
    if identity.status != IdentityStatus::Active {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "account is not active"})),
        )
            .into_response();
    }
    let token = match crate::api::jwt::generate_identity_token(identity.id, &["user"], &[]) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response()
        }
    };
    redirect(append_query(redirect_to, "token", &token))
}

pub async fn oidc_callback(
    State(state): State<ApiState>,
    Path(provider): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !matches!(provider.as_str(), "oidc" | "oauth2") {
        return bad("unsupported provider");
    }
    if let Some(error) = query.get("error") {
        return bad(format!(
            "{}: {}",
            error,
            query.get("error_description").cloned().unwrap_or_default()
        ));
    }
    let Some(code) = query.get("code") else {
        return bad("missing code");
    };
    let Some(sso_state) = query.get("state") else {
        return bad("missing state");
    };
    let stored = match take_state(&state, sso_state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    if stored.provider != provider {
        return bad("provider/state mismatch");
    }
    let tenant = match state.tenant.get(stored.tenant_id).await {
        Ok(Some(t)) => t,
        _ => return bad("tenant not found"),
    };
    let (config, client_secret) = match provider_config(&state, &tenant, &provider).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let meta = match discover(&config).await {
        Ok(v) => v,
        Err(e) => return bad(e),
    };
    let Some(token_endpoint) = config_str(&meta, "token_endpoint") else {
        return bad("token_endpoint is not configured");
    };
    let Some(client_id) = config_str(&config, "client_id") else {
        return bad("client_id is not configured");
    };
    let redirect_uri = config_str(&config, "redirect_uri")
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "{}/api/v1/auth/sso/{}/callback",
                public_base(&headers),
                provider
            )
        });
    let token_auth = config_str(&config, "token_auth_method").unwrap_or("client_secret_post");
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.clone()),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id.to_string()),
        (
            "code_verifier",
            stored.code_verifier.clone().unwrap_or_default(),
        ),
    ];
    let mut token_request = reqwest::Client::new().post(token_endpoint);
    if token_auth == "client_secret_basic" {
        token_request = token_request.basic_auth(client_id, Some(&client_secret));
    } else if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let token_response = match token_request
        .form(&form)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return bad(format!("token exchange failed: {e}")),
    };
    if !token_response.status().is_success() {
        let text = token_response.text().await.unwrap_or_default();
        return bad(format!("token exchange rejected: {text}"));
    }
    let mut tokens: Value = match token_response.json().await {
        Ok(v) => v,
        Err(e) => return bad(format!("token response invalid: {e}")),
    };
    // 部分厂商把 token 也包在信封里（如 {"code":0,"data":{...}}），用 token_root 解包
    if let Some(root) = config_str(&config, "token_root") {
        tokens = unwrap_path(tokens, root);
    }
    let access_token = tokens
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let claims = if let Some(userinfo) = config_str(&meta, "userinfo_endpoint") {
        match reqwest::Client::new()
            .get(userinfo)
            .bearer_auth(access_token)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => match r.json::<Value>().await {
                // userinfo_root 用于解包非标准信封，默认不处理（标准 OIDC 为扁平结构）
                Ok(v) => match config_str(&config, "userinfo_root") {
                    Some(root) => unwrap_path(v, root),
                    None => v,
                },
                Err(e) => return bad(format!("userinfo response invalid: {e}")),
            },
            Ok(r) => return bad(format!("userinfo rejected: {}", r.status())),
            Err(e) => return bad(format!("userinfo failed: {e}")),
        }
    } else if let Some(id_token) = tokens.get("id_token").and_then(Value::as_str) {
        let issuer = config_str(&meta, "issuer");
        match verify_id_token(id_token, &meta, client_id, issuer, stored.nonce.as_deref()).await {
            Ok(v) => v,
            Err(e) => return bad(e),
        }
    } else {
        return bad("provider returned neither userinfo nor an ID token");
    };
    let subject = claims
        .get(config_str(&config, "subject_claim").unwrap_or("sub"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            claims
                .get("email")
                .and_then(Value::as_str)
                .map(str::to_string)
        });
    let Some(subject) = subject else {
        return bad("SSO subject claim is missing");
    };
    if claims.get("email_verified").and_then(Value::as_bool) == Some(false) {
        return bad("identity provider reports an unverified email");
    }
    let email = claims
        .get(config_str(&config, "email_claim").unwrap_or("email"))
        .and_then(Value::as_str);
    let name = claims
        .get(config_str(&config, "name_claim").unwrap_or("name"))
        .and_then(Value::as_str);
    let username = claims
        .get(config_str(&config, "username_claim").unwrap_or("preferred_username"))
        .and_then(Value::as_str);
    let identity =
        match provision_identity(&state, &tenant, &provider, &subject, email, name, username).await
        {
            Ok(i) => i,
            Err(e) => return bad(e),
        };
    finish_login(
        &identity,
        stored.redirect_to.as_deref().unwrap_or("/"),
    )
    .await
}

#[cfg(feature = "server")]
fn saml_endpoints(config: &Value, base: &str, tenant_slug: &str) -> (String, String, String) {
    let entity_id = config_str(config, "sp_entity_id")
        .map(str::to_string)
        .unwrap_or_else(|| format!("{base}/api/v1/auth/sso/saml/{tenant_slug}/metadata"));
    let acs = format!("{base}/api/v1/auth/sso/saml/{tenant_slug}/acs");
    let metadata = format!("{base}/api/v1/auth/sso/saml/{tenant_slug}/metadata");
    (entity_id, acs, metadata)
}

#[cfg(feature = "server")]
fn saml_provider_for(
    config: &Value,
    base: &str,
    tenant_slug: &str,
) -> Result<(risaml::raw::IdentityProvider, risaml::raw::ServiceProvider), String> {
    use risaml::raw::metadata::{Endpoint, IdpMetadataConfig, SpMetadataConfig};
    use risaml::raw::{Binding, EntitySetting, IdentityProvider, ServiceProvider};
    let issuer = config_str(config, "idp_entity_id")
        .or_else(|| config_str(config, "issuer"))
        .ok_or("idp_entity_id is required")?;
    let sso_url = config_str(config, "idp_sso_url").ok_or("idp_sso_url is required")?;
    let cert = config_str(config, "idp_cert").ok_or("idp_cert is required")?;
    let (entity_id, acs, _) = saml_endpoints(config, base, tenant_slug);
    let sp = ServiceProvider::from_config(
        &SpMetadataConfig {
            entity_id,
            signing_certs: Vec::new(),
            encrypt_certs: Vec::new(),
            authn_requests_signed: false,
            want_assertions_signed: true,
            name_id_format: Vec::new(),
            single_logout_service: Vec::new(),
            assertion_consumer_service: vec![Endpoint::new(Binding::Post, acs)],
            elements_order: None,
        },
        EntitySetting::default(),
    )
    .map_err(|e| e.to_string())?;
    let idp = IdentityProvider::from_config(
        &IdpMetadataConfig {
            entity_id: issuer.to_string(),
            signing_certs: vec![cert.to_string()],
            encrypt_certs: Vec::new(),
            want_authn_requests_signed: false,
            name_id_format: Vec::new(),
            single_sign_on_service: vec![Endpoint::new(Binding::Redirect, sso_url.to_string())],
            single_logout_service: Vec::new(),
            elements_order: None,
        },
        EntitySetting::default(),
    )
    .map_err(|e| e.to_string())?;
    Ok((idp, sp))
}

pub async fn saml_metadata(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    headers: HeaderMap,
) -> Response {
    let tenant = match tenant_by_slug(&state, &tenant_slug).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let (config, _) = match provider_config(&state, &tenant, "saml").await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let base = public_base(&headers);
    let (_, sp) = match saml_provider_for(&config, &base, &tenant_slug) {
        Ok(v) => v,
        Err(e) => return bad(e),
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/samlmetadata+xml")],
        sp.metadata_xml().to_string(),
    )
        .into_response()
}

pub async fn saml_start(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let tenant = match tenant_by_slug(&state, &tenant_slug).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let (config, _) = match provider_config(&state, &tenant, "saml").await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let base = public_base(&headers);
    let redirect_to = safe_redirect(query.get("redirect_to").map(String::as_str));
    let state_key = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let build_config = config.clone();
    let build_slug = tenant_slug.clone();
    let build_key = state_key.clone();
    let built = tokio::task::spawn_blocking(move || {
        let (idp, sp) = saml_provider_for(&build_config, &base, &build_slug)?;
        use risaml::raw::{Binding, LoginRequestOptions};
        let options = LoginRequestOptions {
            relay_state: Some(&build_key),
            ..Default::default()
        };
        let ctx = sp
            .create_login_request_with_options(&idp, Binding::Redirect, &options)
            .map_err(|e| format!("SAML request creation failed: {e}"))?;
        if !ctx.context.starts_with("http") {
            return Err("failed to build SAML redirect URL".to_string());
        }
        Ok::<(String, String), String>((ctx.context, ctx.id))
    })
    .await;
    let (request_url, request_id) = match built {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return bad(e),
        Err(e) => return bad(format!("SAML request task failed: {e}")),
    };
    let repo = SsoStateRepository::new(state.agent_repo.pool().clone());
    if let Err(e) = repo
        .create(
            &state_key,
            tenant.id,
            "saml",
            Some(&request_id),
            None,
            Some(&redirect_to),
            STATE_TTL_SECS,
        )
        .await
    {
        return bad(e.to_string());
    }
    redirect(request_url)
}

pub async fn saml_acs(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let tenant = match tenant_by_slug(&state, &tenant_slug).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Some(encoded) = form.get("SAMLResponse").cloned() else {
        return bad("missing SAMLResponse");
    };
    let Some(relay_state) = form.get("RelayState").cloned() else {
        return bad("missing RelayState");
    };
    let stored = match take_state(&state, &relay_state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    if stored.provider != "saml" || stored.tenant_id != tenant.id {
        return bad("state/tenant mismatch");
    }
    let Some(request_id) = stored.code_verifier.clone() else {
        return bad("missing SAML request id");
    };
    let (config, _) = match provider_config(&state, &tenant, "saml").await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let base = public_base(&headers);
    let parse_slug = tenant_slug.clone();
    let email_attribute = config_str(&config, "saml_email_attribute").map(str::to_string);
    let parsed = tokio::task::spawn_blocking(move || {
        let (idp, sp) = saml_provider_for(&config, &base, &parse_slug)?;
        use risaml::raw::{Binding, HttpRequest};
        let request = HttpRequest::post(vec![
            ("SAMLResponse".into(), encoded),
            ("RelayState".into(), relay_state),
        ]);
        let flow = sp
            .parse_login_response_with_request_id(&idp, Binding::Post, &request, &request_id)
            .map_err(|e| format!("SAML response rejected: {e}"))?;
        let name_id = flow
            .extract
            .get_str("nameID")
            .unwrap_or_default()
            .to_string();
        if name_id.is_empty() {
            return Err("SAML assertion has no NameID".to_string());
        }
        let email = email_attribute
            .as_deref()
            .and_then(|attr| flow.extract.get_str(&format!("attributes.{attr}")))
            .map(str::to_string)
            .or_else(|| flow.extract.get_str("attributes.email").map(str::to_string))
            .or_else(|| flow.extract.get_str("attributes.mail").map(str::to_string))
            .or_else(|| name_id.contains('@').then(|| name_id.clone()));
        let name = flow
            .extract
            .get_str("attributes.displayName")
            .or_else(|| flow.extract.get_str("attributes.name"))
            .map(str::to_string);
        Ok::<(String, Option<String>, Option<String>), String>((name_id, email, name))
    })
    .await;
    let (name_id, email, name) = match parsed {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return bad(e),
        Err(e) => return bad(format!("SAML response task failed: {e}")),
    };
    let identity = match provision_identity(
        &state,
        &tenant,
        "saml",
        &name_id,
        email.as_deref(),
        name.as_deref(),
        email.as_deref(),
    )
    .await
    {
        Ok(i) => i,
        Err(e) => return bad(e),
    };
    finish_login(
        &identity,
        stored.redirect_to.as_deref().unwrap_or("/"),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unwrap_path_reads_nested_envelope() {
        let value = json!({
            "code": 0,
            "msg": "success",
            "data": { "open_id": "ou_123", "name": "张三" }
        });
        let inner = unwrap_path(value, "data");
        assert_eq!(inner.get("open_id").and_then(Value::as_str), Some("ou_123"));
        assert_eq!(inner.get("name").and_then(Value::as_str), Some("张三"));
    }

    #[test]
    fn unwrap_path_supports_dot_segments() {
        let value = json!({ "a": { "b": { "c": 42 } } });
        assert_eq!(unwrap_path(value, "a.b").get("c"), Some(&json!(42)));
    }

    #[test]
    fn unwrap_path_leaves_value_when_segment_missing() {
        let value = json!({ "sub": "abc" });
        let out = unwrap_path(value, "data");
        assert_eq!(out.get("sub").and_then(Value::as_str), Some("abc"));
    }

    #[test]
    fn unwrap_path_is_noop_for_flat_response() {
        let value = json!({ "sub": "abc", "email": "a@b.c" });
        let out = unwrap_path(value, "");
        assert_eq!(out.get("email").and_then(Value::as_str), Some("a@b.c"));
    }

    #[test]
    fn query_value_keeps_unreserved_characters() {
        let encoded =
            utf8_percent_encode("https://skill-garden.local/cb?a=b", QUERY_VALUE).to_string();
        // 保留 unreserved，飞书等 IdP 会对 redirect_uri 做字面比对
        assert!(encoded.contains("skill-garden.local"));
        assert!(!encoded.contains("%2D"));
        assert!(!encoded.contains("%2E"));
        // 分隔符仍须编码
        assert!(encoded.contains("%3A"));
        assert!(encoded.contains("%2F"));
    }
}
