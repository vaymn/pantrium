//! Who is calling: browser session cookie, or `Authorization: Bearer pnt_...` API token. The
//! extractors ([`AuthUser`], [`AnyUser`], [`AdminUser`]) and the `/mcp` middleware; the login,
//! signup, password and token routes are in `routes/auth.rs`.

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{header, request::Parts, HeaderMap, HeaderValue},
    middleware::Next,
    response::{IntoResponse, Response},
};
use pantrium_core::auth::{self, User};
use pantrium_mcp::McpUser;
use std::net::SocketAddr;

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
pub(crate) fn client_ip(
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
    trust_proxy: bool,
) -> String {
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

pub(crate) fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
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
