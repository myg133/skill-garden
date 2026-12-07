//! Agent bootstrap endpoints.
//!
//! - `GET /agent/setup.md`  — the setup prompt agents are told to read (public)
//! - `POST /api/v1/agent/bootstrap` — one-time token → API key (public, token-gated).
//!
//! The token is single-use and has no TTL, so the guide spells out explicitly
//! that a second redemption must stop the agent instead of retrying.

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

use super::helpers::ApiState;
use crate::services::agent_setup::{AgentSetupService, RedeemError};

/// Rendered with `{base}` replaced by the request's public base URL, so the
/// document is self-contained and agents never have to guess the host.
const AGENT_SETUP_MD: &str = include_str!("../../../assets/agent-setup.md");

fn public_base(headers: &HeaderMap) -> String {
    if let Ok(base) = std::env::var("SKILLGARDEN_PUBLIC_URL") {
        if !base.trim().is_empty() {
            return base.trim().trim_end_matches('/').to_string();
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

fn client_ip(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Public, cacheable setup guide. No secrets inside — the token is supplied by
/// the user in the copy-paste line, not by this document.
pub async fn setup_md_handler(headers: HeaderMap) -> Response {
    let body = AGENT_SETUP_MD.replace("{base}", &public_base(&headers));
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        body,
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct BootstrapBody {
    pub token: String,
}

/// Redeem a one-time token for the API key the user created.
pub async fn bootstrap_handler(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Json(body): Json<BootstrapBody>,
) -> Response {
    let token = body.token.trim();
    if token.is_empty() {
        return error(StatusCode::BAD_REQUEST, "token is required");
    }

    let service = AgentSetupService::new(state.agent_repo.pool().clone());
    let ip = client_ip(&headers);
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());

    match service.redeem(token, ip.as_deref(), ua).await {
        Ok(api_key) => {
            let base = public_base(&headers);
            Json(serde_json::json!({
                "api_key": api_key,
                "server_url": base,
                "mcp_endpoint": format!("{base}/mcp"),
            }))
            .into_response()
        }
        Err(RedeemError::AlreadyUsed) => error(
            StatusCode::CONFLICT,
            "already_used: this token has already been redeemed. Ask the user to create a new API key and copy a fresh setup line. Do not retry.",
        ),
        Err(RedeemError::NotFound) => error(
            StatusCode::NOT_FOUND,
            "not_found: unknown token. Ask the user to copy the setup line again.",
        ),
        Err(RedeemError::Internal(e)) => {
            tracing::error!("agent bootstrap failed: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
        }
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": message, "code": message.split(':').next().unwrap_or("error") })),
    )
        .into_response()
}
