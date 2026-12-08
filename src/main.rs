//! SkillGarden - 企业级 AI Skills 共享平台
//!
//! 核心功能：
//! - Skills 注册与发现
//! - Skills 全文搜索
//! - Skills 贡献与评价
//! - 置信度权重机制

use anyhow::Result;
use axum::{
    extract::Request,
    middleware::{self, Next},
    response::Response,
};
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{
        sse::{Event, Sse},
        IntoResponse,
    },
    routing::{get, post},
    Router,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use tokio_stream::StreamExt;
use tower::ServiceExt;
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use uuid::Uuid;

use skillgarden::api::create_api_router;
use skillgarden::api::http_state::{
    AppRouterState, HttpState, SseSession, SseState, SSE_IDLE_TIMEOUT_SECS,
};
use skillgarden::db::repositories::{
    AgentRepository, AuditLogRepository, AuditRepository, EvaluationRepository, SkillRepository,
    VersionRepository,
};
use skillgarden::{mcp::McpServer, AppState};

async fn request_logging_middleware(req: Request, next: Next) -> Response {
    let start = Instant::now();
    let method = req.method().to_string();
    let uri = req.uri().to_string();

    let response = next.run(req).await;
    let latency_ms = start.elapsed().as_millis();
    let status = response.status();

    tracing::info!("{} {} {} {}ms", method, uri, status.as_u16(), latency_ms);
    response
}

/// 解析 Admin SPA 构建产物目录，默认 ./admin/dist。
///
/// `SKILLGARDEN_ADMIN_DIST` 为空或纯空白时视为显式关闭静态托管并返回 `None`，
/// 避免空相对路径被解析为 CWD 而误托管仓库根目录。相对路径按 CWD 解析。
fn admin_dist_path() -> Option<PathBuf> {
    let configured = match std::env::var("SKILLGARDEN_ADMIN_DIST") {
        Ok(raw) if raw.trim().is_empty() => return None,
        Ok(raw) => raw,
        Err(_) => "admin/dist".to_string(),
    };
    let path = PathBuf::from(configured.trim());
    if path.is_absolute() {
        Some(path)
    } else {
        Some(
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(path),
        )
    }
}

/// API / MCP / SSE / 健康检查前缀不得回退到 SPA 的 index.html
fn is_reserved_route(path: &str) -> bool {
    ["/api", "/mcp", "/sse", "/health"]
        .iter()
        .any(|prefix| path == *prefix || path.starts_with(&format!("{}/", prefix)))
}

fn api_not_found_response() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json")],
        r#"{"error":"Not found"}"#,
    )
        .into_response()
}

async fn mcp_handler(
    State(state): State<Arc<AppRouterState>>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl IntoResponse {
    let server = state.http.mcp_server.read().await;
    let auth_header = headers.get("authorization").and_then(|v| v.to_str().ok());
    let result = server.handle_jsonrpc(&body, auth_header).await;
    match result {
        Ok(response) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            response,
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(header::CONTENT_TYPE, "application/json")],
            format!("{{\"error\": \"{}\"}}", e),
        )
            .into_response(),
    }
}

async fn health_handler(State(state): State<Arc<AppRouterState>>) -> impl IntoResponse {
    let skills_count = state.registry.count().await.unwrap_or(0);
    let response = serde_json::json!({
        "status": "OK",
        "version": env!("CARGO_PKG_VERSION"),
        "skills_count": skills_count
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        response.to_string(),
    )
}

async fn sse_handler(State(state): State<Arc<AppRouterState>>) -> impl IntoResponse {
    let session_id = Uuid::new_v4().to_string();
    let (tx, rx) = tokio::sync::broadcast::channel::<String>(100);

    {
        let mut sessions = state.sse.sessions.write().await;
        sessions.insert(
            session_id.clone(),
            SseSession {
                tx: tx.clone(),
                last_activity: Instant::now(),
            },
        );
    }

    let message_endpoint = format!("/sse/{}", session_id);

    let endpoint_event = Event::default().event("endpoint").data(&message_endpoint);

    let stream = tokio_stream::wrappers::BroadcastStream::new(rx).map(move |result| match result {
        Ok(msg) => Ok::<_, std::convert::Infallible>(Event::default().event("message").data(msg)),
        Err(e) => {
            tracing::warn!("SSE broadcast error: {}", e);
            Ok(Event::default().event("error").data("broadcast error"))
        }
    });

    let initial_stream =
        tokio_stream::iter(vec![Ok::<_, std::convert::Infallible>(endpoint_event)]);

    let combined_stream = initial_stream.chain(stream);

    Sse::new(combined_stream).keep_alive(axum::response::sse::KeepAlive::default())
}

async fn sse_message_handler(
    State(state): State<Arc<AppRouterState>>,
    Path(session_id): Path<String>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl IntoResponse {
    // Update last_activity timestamp (write lock short scope)
    {
        let mut sessions = state.sse.sessions.write().await;
        if let Some(session) = sessions.get_mut(&session_id) {
            session.last_activity = Instant::now();
        } else {
            return (
                StatusCode::NOT_FOUND,
                [(header::CONTENT_TYPE, "application/json")],
                r#"{"error":"session not found"}"#,
            )
                .into_response();
        }
    }

    let sessions = state.sse.sessions.read().await;
    if let Some(session) = sessions.get(&session_id) {
        let tx = session.tx.clone();
        drop(sessions); // release read lock before MCP processing
        let mcp_server = state.http.mcp_server.read().await;
        let auth_header = headers.get("authorization").and_then(|v| v.to_str().ok());
        match mcp_server.handle_jsonrpc(&body, auth_header).await {
            Ok(response) => {
                if tx.send(response).is_err() {
                    let mut sessions = state.sse.sessions.write().await;
                    sessions.remove(&session_id);
                }
            }
            Err(e) => {
                let error_response = format!("{{\"error\": \"{}\"}}", e);
                if tx.send(error_response).is_err() {
                    let mut sessions = state.sse.sessions.write().await;
                    sessions.remove(&session_id);
                }
            }
        }
        (
            StatusCode::ACCEPTED,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"status":"accepted"}"#,
        )
            .into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"error":"session not found"}"#,
        )
            .into_response()
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            tracing::info!("Received Ctrl+C, shutting down gracefully...");
        },
        _ = terminate => {
            tracing::info!("Received SIGTERM, shutting down gracefully...");
        },
    }
}

async fn run_http_server(state: AppState, port: u16) -> Result<()> {
    let pool = sqlx::PgPool::connect(
        &std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://localhost:5432/skillgarden".to_string()),
    )
    .await?;
    let eval_repo = EvaluationRepository::new(pool.clone());
    let agent_repo = AgentRepository::new(pool.clone());
    let audit_log_repo = AuditLogRepository::new(pool.clone());
    let audit_repo = AuditRepository::new(audit_log_repo);
    let skill_repo = SkillRepository::new(pool.clone());
    let version_repo = VersionRepository::new(pool.clone());
    let group_perm_override_repo = skillgarden::db::repositories::group_permission_override::GroupPermissionOverrideRepository::new(pool.clone());
    let idp = skillgarden::services::IdentityProviderService::new(pool.clone());
    let login_rate_limiter =
        skillgarden::utils::RateLimiter::new(skillgarden::utils::RateLimitConfig {
            max_per_window: 5,
            window_secs: 300, // 5次/5分钟
        });
    // API Key 限流器：具体上限由每个 Key 的 rate_limit 决定（每分钟），0 = 不限制
    let api_key_rate_limiter =
        skillgarden::utils::RateLimiter::new(skillgarden::utils::RateLimitConfig {
            max_per_window: 0,
            window_secs: 60,
        });
    let evaluator =
        skillgarden::services::EvaluatorService::new(state.data_dir.join("evaluations"), eval_repo);
    // Initialize sandbox (isolation network + background cleanup)
    state.sandbox.initialize().await?;
    let sandbox = state.sandbox.clone();
    let skill_git = skillgarden::services::SkillGitService::new(state.data_dir.clone());
    // Ensure skill git directories exist
    skill_git.ensure_dirs()?;
    let mcp_server = McpServer::new(
        state.registry.clone(),
        state.search.clone(),
        evaluator.clone(),
        state.session.clone(),
        state.org_tool.clone(),
        state.tool_router.clone(),
        sandbox,
        state.api_key.clone(),
        state.identity.clone(),
        state.audit.clone(),
        state.permission.clone(),
        state.download_token_repo.clone(),
        PathBuf::from("cli-dist"),
        state.organization.clone(),
        skill_repo.clone(),
        api_key_rate_limiter.clone(),
    );
    let mcp_server_arc = Arc::new(tokio::sync::RwLock::new(mcp_server));

    let http_state = HttpState {
        mcp_server: mcp_server_arc,
    };
    let sse_state = SseState::new();
    let sse_state_clone = sse_state.clone();

    // Clone session service for the background DB cleanup task
    let session_service = state.session.clone();

    let app_state: Arc<AppRouterState> = Arc::new(AppRouterState {
        http: http_state,
        sse: sse_state,
        registry: state.registry,
        search: state.search,
        evaluator,
        agent_repo,
        audit_repo,
        organization: state.organization.clone(),
        session: state.session.clone(),
        org_tool: state.org_tool.clone(),
        sandbox: state.sandbox.clone(),
        git_proxy: state.git_proxy.clone(),
        skill_git,
        version_repo,
        skill_repo,
        download_token_repo: state.download_token_repo.clone(),
        tenant: state.tenant.clone(),
        identity: state.identity.clone(),
        role: state.role.clone(),
        group: state.group.clone(),
        api_key: state.api_key.clone(),
        audit: state.audit.clone(),
        system_role_assignment: state.system_role_assignment.clone(),
        tenant_role_assignment: state.tenant_role_assignment.clone(),
        role_permission: state.role_permission.clone(),
        org_join_request: state.org_join_request.clone(),
        permission: state.permission.clone(),
        idp,
        login_rate_limiter: login_rate_limiter.clone(),
        api_key_rate_limiter,
        group_perm_override_repo: group_perm_override_repo.clone(),
        tenant_config: state.tenant_config.clone(),
    });

    // Spawn background SSE session cleanup task (runs every 60 seconds)
    tokio::spawn(async move {
        let idle_timeout = std::time::Duration::from_secs(SSE_IDLE_TIMEOUT_SECS);
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            interval.tick().await;
            sse_state_clone.cleanup_idle(idle_timeout).await;
        }
    });

    // Spawn background DB session cleanup task (runs every 120 seconds, 30 min idle timeout)
    let db_idle_secs: i64 = 1800; // 30 minutes
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(120));
        loop {
            interval.tick().await;
            match session_service.end_idle_sessions(db_idle_secs).await {
                Ok(count) if count > 0 => {
                    tracing::info!("DB session cleanup: ended {} idle sessions", count);
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!("DB session cleanup error: {}", e);
                }
            }
        }
    });

    let api_router = create_api_router(app_state.clone());

    let mut app = Router::new()
        .route("/health", get(health_handler))
        .route("/mcp", post(mcp_handler))
        .route("/sse", get(sse_handler))
        .route("/sse/:session_id", post(sse_message_handler))
        .merge(api_router)
        .with_state(app_state);

    // 仅当目录存在且包含 index.html 时才托管 Admin SPA；未匹配的 API 前缀仍返回 JSON 404
    match admin_dist_path() {
        Some(admin_dist) if admin_dist.is_dir() && admin_dist.join("index.html").is_file() => {
            info!("Serving admin SPA from {}", admin_dist.display());
            let index = admin_dist.join("index.html");
            let serve_dir = tower_http::services::ServeDir::new(admin_dist)
                .fallback(tower_http::services::ServeFile::new(index));
            app = app.fallback_service(tower::service_fn(move |req: Request| {
                let serve_dir = serve_dir.clone();
                async move {
                    if is_reserved_route(req.uri().path()) {
                        return Ok::<_, std::convert::Infallible>(api_not_found_response());
                    }
                    match serve_dir.oneshot(req).await {
                        Ok(response) => Ok(response.into_response()),
                        Err(never) => match never {},
                    }
                }
            }));
        }
        Some(admin_dist) => {
            tracing::warn!(
                "Admin SPA not hosted: {} does not exist or lacks index.html (static hosting skipped)",
                admin_dist.display()
            );
        }
        None => {
            info!(
                "Admin SPA not hosted: SKILLGARDEN_ADMIN_DIST is empty (static hosting disabled)"
            );
        }
    }

    let app = app.layer(middleware::from_fn(request_logging_middleware));

    let addr = format!("0.0.0.0:{}", port);
    info!("Starting HTTP server on http://{}", addr);
    info!(
        "SSE session idle timeout: {}s (cleanup runs every 60s)",
        SSE_IDLE_TIMEOUT_SECS
    );

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    // Load environment variables from .env file
    dotenvy::dotenv().ok();

    // 容器 / CI 环境里没有全局 git 身份，而技能仓库的 commit、tag 都需要作者信息
    // （报错 "Author identity unknown" / "Committer identity unknown"）。
    // 用进程级环境变量兜底，比在每个 git 调用点传 -c 更不容易漏。
    if std::env::var_os("GIT_AUTHOR_NAME").is_none() {
        std::env::set_var("GIT_AUTHOR_NAME", "SkillGarden");
        std::env::set_var("GIT_AUTHOR_EMAIL", "skillgarden@localhost");
    }
    if std::env::var_os("GIT_COMMITTER_NAME").is_none() {
        std::env::set_var("GIT_COMMITTER_NAME", "SkillGarden");
        std::env::set_var("GIT_COMMITTER_EMAIL", "skillgarden@localhost");
    }

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    info!("Starting SkillGarden v{}", env!("CARGO_PKG_VERSION"));

    // 自检：CLI 分发产物（cli-dist/<version>/<target>/）缺失时明确告警。
    // 以前这种情况要等用户调 cli.setup 才暴露成 "binary not available"。
    let cli_version = env!("CARGO_PKG_VERSION");
    for target in ["linux-x86_64", "windows-x86_64"] {
        let binary = if target.starts_with("windows") {
            "skillgarden.exe"
        } else {
            "skillgarden"
        };
        let path = std::path::Path::new("cli-dist")
            .join(cli_version)
            .join(target)
            .join(binary);
        if path.exists() {
            info!("CLI artifact ready: {}", path.display());
        } else {
            tracing::warn!(
                "CLI artifact missing: {} — cli.setup will fail for {target}",
                path.display()
            );
        }
    }


    let data_dir = std::env::var("SKILLGARDEN_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data"));
    // 转为绝对路径，避免 tokio 线程中当前工作目录变化导致路径错误
    let data_dir = if data_dir.is_absolute() {
        data_dir
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(&data_dir)
    };

    std::fs::create_dir_all(&data_dir)?;
    std::fs::create_dir_all(&data_dir.join("registry"))?;
    std::fs::create_dir_all(&data_dir.join("evaluations"))?;
    std::fs::create_dir_all(&data_dir.join("search_index"))?;

    let state = AppState::new(data_dir.clone()).await?;

    info!("SkillGarden initialized successfully");
    info!(
        "Registry: {} skills",
        state.registry.count().await.unwrap_or(0)
    );

    let port = std::env::var("SKILLGARDEN_HTTP_PORT")
        .unwrap_or_else(|_| "8080".to_string())
        .parse::<u16>()?;

    info!(
        "Starting MCP server with streamable-http + SSE transport on port {}",
        port
    );
    run_http_server(state, port).await?;

    Ok(())
}
