//! Account routes: login, logout, signup, the user's own details and password, API tokens.

use axum::{
    extract::{ConnectInfo, Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Extension, Json, Router,
};
use pantrium_core::auth::{self, ApiToken, User};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use uuid::Uuid;

use crate::auth::{client_ip, cookie};
use crate::{AnyUser, ApiError, AppState, AuthUser, SESSION_COOKIE};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me).patch(update_me))
        .route("/auth/password", post(change_password))
        .route("/auth/signup", post(signup))
        .route("/auth/config", get(config))
        .route("/tokens", get(list_tokens).post(create_token))
        .route("/tokens/{id}", delete(revoke_token).patch(rename_token))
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
struct Login {
    email: String,
    password: String,
}

async fn login(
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

async fn logout(State(s): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    if let Some(c) = cookie(&headers, SESSION_COOKIE) {
        auth::logout(&s.pool, c).await?;
    }
    let mut r = StatusCode::NO_CONTENT.into_response();
    r.headers_mut()
        .insert(header::SET_COOKIE, session_cookie(&s, "", 0));
    Ok(r)
}

/// What the login page needs to know before anyone is logged in.
async fn config(State(s): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "signup": s.signup }))
}

/// Creates an account and logs it in (201 + session cookie).
async fn signup(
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

async fn me(AnyUser(u): AnyUser) -> Json<User> {
    Json(u)
}

async fn update_me(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Json(p): Json<auth::NamesPatch>,
) -> Result<Json<User>, ApiError> {
    Ok(Json(auth::update_names(&s.pool, u.id, p).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordBody {
    current: String,
    new: String,
}

/// Changes the password: the current one is checked and throttled like a login; the other
/// sessions are closed, the caller's stays open.
async fn change_password(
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

async fn list_tokens(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
) -> Result<Json<Vec<ApiToken>>, ApiError> {
    Ok(Json(auth::list_tokens(&s.pool, u.id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewToken {
    name: String,
}

#[derive(Serialize)]
struct CreatedToken {
    #[serde(flatten)]
    token: ApiToken,
    /// Shown once.
    secret: String,
}

async fn create_token(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Json(n): Json<NewToken>,
) -> Result<(StatusCode, Json<CreatedToken>), ApiError> {
    let (token, secret) = auth::create_token(&s.pool, u.id, &n.name).await?;
    Ok((StatusCode::CREATED, Json(CreatedToken { token, secret })))
}

async fn rename_token(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Path(id): Path<Uuid>,
    Json(n): Json<NewToken>,
) -> Result<Json<ApiToken>, ApiError> {
    Ok(Json(auth::rename_token(&s.pool, u.id, id, &n.name).await?))
}

async fn revoke_token(
    State(s): State<AppState>,
    AuthUser(u): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    auth::revoke_token(&s.pool, u.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
