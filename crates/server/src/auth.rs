//! Authentication: browser session cookie, or `Authorization: Bearer pnt_...` API token.

use axum::{
    extract::{ConnectInfo, FromRequestParts, Path, Request, State},
    http::{header, request::Parts, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension, Json,
};
use pantrium_core::auth::{self, ApiToken, User};
use pantrium_mcp::McpUser;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use uuid::Uuid;

use crate::{ApiError, AppState};

pub const SESSION_COOKIE: &str = "pantrium_session";

/// The authenticated user of a request. Rejects with 401 otherwise, and with 403
/// (`must_change_password`) while a password reset by an admin has not been followed by a change.
pub struct AuthUser(pub User);

/// Like [`AuthUser`], but also lets through a user who must change their password: only for
/// `/auth/me` and `/auth/password`.
pub struct AnyUser(pub User);

/// An administrator, from a browser session only: API tokens (the MCP agent) never get admin
/// rights. 401 without a session, 403 for anyone else.
pub struct AdminUser(pub User);

async fn request_user(parts: &Parts, s: &AppState) -> Result<Option<User>, ApiError> {
    Ok(if let Some(t) = bearer(&parts.headers) {
        auth::token_user(&s.pool, t).await?
    } else if let Some(c) = cookie(&parts.headers, SESSION_COOKIE) {
        auth::session_user(&s.pool, c).await?
    } else {
        None
    })
}

/// `Authorization: Bearer <token>`; the scheme is case-insensitive (RFC 6750).
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let v = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = v.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// Client IP for throttling: the TCP peer address, or, behind a trusted reverse proxy, the last
/// `X-Forwarded-For` entry (the one the proxy added). Without a proxy the header is ignored:
/// a client could send a new one with each attempt.
fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>, trust_proxy: bool) -> String {
    let forwarded = || {
        headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .map(|ip| ip.trim().to_string())
    };
    trust_proxy
        .then(forwarded)
        .flatten()
        .or_else(|| peer.map(|p| p.ip().to_string()))
        .unwrap_or_else(|| "direct".into())
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, s: &AppState) -> Result<Self, ApiError> {
        let u = request_user(parts, s)
            .await?
            .ok_or(ApiError::Unauthorized)?;
        if u.must_change_password {
            return Err(ApiError::MustChangePassword);
        }
        Ok(AuthUser(u))
    }
}

impl FromRequestParts<AppState> for AnyUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, s: &AppState) -> Result<Self, ApiError> {
        let u = request_user(parts, s)
            .await?
            .ok_or(ApiError::Unauthorized)?;
        Ok(AnyUser(u))
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, s: &AppState) -> Result<Self, ApiError> {
        if bearer(&parts.headers).is_some() {
            return Err(ApiError::Forbidden("réservé aux administrateurs"));
        }
        let u = match cookie(&parts.headers, SESSION_COOKIE) {
            Some(c) => auth::session_user(&s.pool, c).await?,
            None => None,
        }
        .ok_or(ApiError::Unauthorized)?;
        if u.must_change_password {
            return Err(ApiError::MustChangePassword);
        }
        if !u.is_admin {
            return Err(ApiError::Forbidden("réservé aux administrateurs"));
        }
        Ok(AdminUser(u))
    }
}

/// `/mcp` accepts API tokens only (no cookies), and hands the user to the MCP tools.
pub async fn mcp_auth(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    let user = match bearer(req.headers()) {
        Some(t) => auth::token_user(&s.pool, t).await,
        None => Ok(None),
    };
    match user {
        // A temporary password not yet replaced: no MCP either (a reset deletes the tokens, but
        // the CLI can still create one).
        Ok(Some(u)) if u.must_change_password => ApiError::MustChangePassword.into_response(),
        Ok(Some(u)) => {
            req.extensions_mut().insert(McpUser(u.id));
            next.run(req).await
        }
        Ok(None) => {
            let mut r = ApiError::Unauthorized.into_response();
            r.headers_mut()
                .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
            r
        }
        Err(e) => ApiError::from(e).into_response(),
    }
}

fn session_cookie(s: &AppState, value: &str, max_age: i64) -> HeaderValue {
    let secure = if s.secure_cookie { "; Secure" } else { "" };
    let c = format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    );
    HeaderValue::from_str(&c).expect("cookie is ASCII")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    email: String,
    password: String,
}

pub async fn login(
    State(s): State<AppState>,
    // Set by `into_make_service_with_connect_info`; absent in tests (oneshot).
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(l): Json<Login>,
) -> Result<Response, ApiError> {
    let ip = client_ip(
        &headers,
        peer.map(|Extension(ConnectInfo(p))| p),
        s.trust_proxy,
    );
    // The throttling key is the address as the server will look it up.
    let key = l.email.trim().to_lowercase();
    s.login_limiter
        .check(&ip, &key)
        .map_err(ApiError::TooManyAttempts)?;
    let session = {
        let _permit = s
            .login_limiter
            .checks
            .acquire()
            .await
            .map_err(|_| ApiError::Unauthorized)?;
        auth::login(&s.pool, &l.email, &l.password).await?
    };
    let Some(session) = session else {
        s.login_limiter.failure(&ip, &key);
        return Ok((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "adresse e-mail ou mot de passe incorrect" })),
        )
            .into_response());
    };
    s.login_limiter.success(&ip, &key);
    let max_age = auth::SESSION_DAYS * 24 * 3600;
    let mut r = Json(session.user).into_response();
    r.headers_mut().insert(
        header::SET_COOKIE,
        session_cookie(&s, &session.token, max_age),
    );
    Ok(r)
}

pub async fn logout(State(s): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    if let Some(c) = cookie(&headers, SESSION_COOKIE) {
        auth::logout(&s.pool, c).await?;
    }
    let mut r = StatusCode::NO_CONTENT.into_response();
    r.headers_mut()
        .insert(header::SET_COOKIE, session_cookie(&s, "", 0));
    Ok(r)
}

/// What the login page needs to know before anyone is logged in.
pub async fn config(State(s): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "signup": s.signup }))
}

/// Creates an account and logs it in (201 + session cookie).
pub async fn signup(
    State(s): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(a): Json<auth::NewAccount>,
) -> Result<Response, ApiError> {
    if !s.signup {
        return Err(ApiError::Forbidden("Les inscriptions sont fermées."));
    }
    let ip = client_ip(
        &headers,
        peer.map(|Extension(ConnectInfo(p))| p),
        s.trust_proxy,
    );
    // Typos and refused passwords are answered before counting: only the attempts that reach
    // the database (they may create an account, or reveal that an address is taken) count.
    let a = a.validate()?;
    s.signup_limiter
        .attempt(&ip)
        .map_err(ApiError::TooManyAttempts)?;
    let session = {
        // Same cap as the login on concurrent Argon2 runs (memory).
        let _permit = s
            .login_limiter
            .checks
            .acquire()
            .await
            .map_err(|_| pantrium_core::Error::Internal("login semaphore closed".into()))?;
        auth::signup(&s.pool, &a).await?
    };
    tracing::info!(user = %session.user.id, "account created");
    let max_age = auth::SESSION_DAYS * 24 * 3600;
    let mut r = (StatusCode::CREATED, Json(session.user)).into_response();
    r.headers_mut().insert(
        header::SET_COOKIE,
        session_cookie(&s, &session.token, max_age),
    );
    Ok(r)
}

pub async fn me(AnyUser(u): AnyUser) -> Json<User> {
    Json(u)
}

pub async fn update_me(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Json(p): Json<auth::NamesPatch>,
) -> Result<Json<User>, ApiError> {
    Ok(Json(auth::update_names(&s.pool, u.id, p).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordBody {
    current: String,
    new: String,
}

/// Changes the password: the current one is checked and throttled like a login; the other
/// sessions are closed, the caller's stays open.
pub async fn change_password(
    State(s): State<AppState>,
    AnyUser(u): AnyUser,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(b): Json<PasswordBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let ip = client_ip(
        &headers,
        peer.map(|Extension(ConnectInfo(p))| p),
        s.trust_proxy,
    );
    // Its own key: wrong current passwords typed from a stolen session must not lock the
    // real user out of logging in.
    let key = format!("password-change:{}", u.email);
    s.login_limiter
        .check(&ip, &key)
        .map_err(ApiError::TooManyAttempts)?;
    let keep = cookie(&headers, SESSION_COOKIE);
    let r = {
        let _permit = s
            .login_limiter
            .checks
            .acquire()
            .await
            .map_err(|_| pantrium_core::Error::Internal("login semaphore closed".into()))?;
        auth::change_password(&s.pool, u.id, &b.current, &b.new, keep).await?
    };
    match r {
        auth::PasswordChange::WrongCurrent => {
            s.login_limiter.failure(&ip, &key);
            Err(ApiError::Core(pantrium_core::Error::Validation(
                "Mot de passe actuel incorrect.".into(),
            )))
        }
        auth::PasswordChange::Done => {
            s.login_limiter.success(&ip, &key);
            tracing::info!(user = %u.id, "password changed");
            Ok(Json(serde_json::json!({ "ok": true })))
        }
    }
}

pub async fn list_tokens(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
) -> Result<Json<Vec<ApiToken>>, ApiError> {
    Ok(Json(auth::list_tokens(&s.pool, u.id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewToken {
    name: String,
}

#[derive(Serialize)]
pub struct CreatedToken {
    #[serde(flatten)]
    token: ApiToken,
    /// Shown once.
    secret: String,
}

pub async fn create_token(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Json(n): Json<NewToken>,
) -> Result<(StatusCode, Json<CreatedToken>), ApiError> {
    let (token, secret) = auth::create_token(&s.pool, u.id, &n.name).await?;
    Ok((StatusCode::CREATED, Json(CreatedToken { token, secret })))
}

pub async fn rename_token(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Path(id): Path<Uuid>,
    Json(n): Json<NewToken>,
) -> Result<Json<ApiToken>, ApiError> {
    Ok(Json(auth::rename_token(&s.pool, u.id, id, &n.name).await?))
}

pub async fn revoke_token(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    auth::revoke_token(&s.pool, u.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
