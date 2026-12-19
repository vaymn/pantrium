//! HTTP API under `/api` and remote MCP under `/mcp`. Handlers are thin: all logic lives in
//! `pantrium-core`. Every data route takes an [`AuthUser`], so nothing is reachable anonymously.

mod auth;
pub mod limit;
mod routes;

pub use auth::{AdminUser, AnyUser, AuthUser, SESSION_COOKIE};

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use pantrium_core::Error;
use sqlx::PgPool;
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub tz: chrono_tz::Tz,
    /// Mark the session cookie `Secure` (true behind HTTPS).
    pub secure_cookie: bool,
    /// Behind a reverse proxy: take the client IP from `X-Forwarded-For`. Otherwise the header
    /// is ignored (anyone could forge it) and the TCP peer address is used.
    pub trust_proxy: bool,
    /// Hosts accepted by the MCP endpoint (DNS rebinding protection), e.g. the public domain.
    pub allowed_hosts: Vec<String>,
    pub login_limiter: std::sync::Arc<limit::LoginLimiter>,
    /// Accounts can be created from the login page (`PANTRIUM_SIGNUP`, default true).
    pub signup: bool,
    pub signup_limiter: std::sync::Arc<limit::SignupLimiter>,
}

pub enum ApiError {
    Core(Error),
    Unauthorized,
    /// Not allowed for this caller or in this configuration (403).
    Forbidden(&'static str),
    TooManyAttempts(std::time::Duration),
    /// After an admin reset: only changing the password is allowed (403 with a flag).
    MustChangePassword,
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError::Core(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let e = match self {
            ApiError::TooManyAttempts(wait) => {
                let mut r = (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(serde_json::json!({ "error": format!("trop de tentatives, réessaie dans {} s", wait.as_secs().max(1)) })),
                )
                    .into_response();
                r.headers_mut().insert(
                    axum::http::header::RETRY_AFTER,
                    wait.as_secs().max(1).into(),
                );
                return r;
            }
            ApiError::Unauthorized => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({ "error": "not authenticated" })),
                )
                    .into_response();
            }
            ApiError::MustChangePassword => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "Choisis un nouveau mot de passe pour continuer.",
                        "must_change_password": true
                    })),
                )
                    .into_response();
            }
            ApiError::Forbidden(msg) => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "error": msg })),
                )
                    .into_response();
            }
            ApiError::Core(e) => e,
        };
        let (status, msg) = match &e {
            Error::NotFound => (StatusCode::NOT_FOUND, "not found".to_string()),
            Error::Validation(m) => (StatusCode::UNPROCESSABLE_ENTITY, m.clone()),
            Error::Conflict(m) => (StatusCode::CONFLICT, m.clone()),
            Error::Internal(m) => {
                tracing::error!("internal error: {m}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal error".to_string(),
                )
            }
            Error::Db(e) => {
                tracing::error!("database error: {e}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal error".to_string(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;
/// A `201 Created` response with the new resource.
type Created<T> = (StatusCode, Json<T>);

/// The whole application: `/api`, `/mcp` (bearer token) and, if given, the built SPA.
/// Version of this build: `PANTRIUM_VERSION` at compile time (set by `deploy/build-release.sh`
/// from `git describe`, e.g. `0.9.0` or `0.9.0-3-gabc1234`), else the crate version. No leading `v`.
pub fn version() -> &'static str {
    let v = option_env!("PANTRIUM_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    v.strip_prefix('v').unwrap_or(v)
}

pub fn app(state: AppState, static_dir: Option<&str>) -> Router {
    let mcp = pantrium_mcp::http_service(state.pool.clone(), state.tz, state.allowed_hosts.clone());
    let mut app = Router::new()
        // Own fallback: an unknown API path is a JSON 404, never the SPA's index.
        .nest(
            "/api",
            router(state.clone())
                .fallback(|| async { ApiError::Core(Error::NotFound).into_response() }),
        )
        .nest_service(
            "/mcp",
            Router::new()
                .fallback_service(mcp)
                .layer(axum::middleware::from_fn_with_state(state, auth::mcp_auth)),
        );
    if let Some(dir) = static_dir {
        app = app.fallback_service(
            ServeDir::new(dir).fallback(ServeFile::new(format!("{dir}/index.html"))),
        );
    }
    app
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me).patch(auth::update_me))
        .route("/auth/password", post(auth::change_password))
        .route("/auth/signup", post(auth::signup))
        .route("/auth/config", get(auth::config))
        .route("/tokens", get(auth::list_tokens).post(auth::create_token))
        .route(
            "/tokens/{id}",
            axum::routing::delete(auth::revoke_token).patch(auth::rename_token),
        )
        .route(
            "/health",
            get(|| async { Json(serde_json::json!({ "ok": true, "version": version() })) }),
        )
        .merge(routes::admin::routes())
        .merge(routes::meals::routes())
        .merge(routes::activities::routes())
        .merge(routes::goals::routes())
        .merge(routes::dishes::routes())
        .merge(routes::foods::routes())
        .merge(routes::own_foods::routes())
        .merge(routes::recipes::routes())
        .merge(routes::weights::routes())
        .merge(routes::measurements::routes())
        .merge(routes::days::routes())
        .with_state(state)
}
