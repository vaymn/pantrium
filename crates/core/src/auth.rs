//! Password login (browser sessions) and API tokens (remote MCP, scripts).
//! Secrets are random 256-bit values; only their SHA-256 is stored.

use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::model::check_name;

pub const SESSION_DAYS: i64 = 30;
/// API tokens start with this prefix so they are easy to recognise (and to scan for if leaked).
pub const TOKEN_PREFIX: &str = "pnt_";
const MIN_PASSWORD_LEN: usize = 8;

/// A real hash to verify against when the user does not exist (constant-time-ish login).
static DUMMY_HASH: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"pantrium-dummy-password")
        .map(|h| h.to_string())
        .unwrap_or_default()
});

fn secret() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn digest(secret: &str) -> Vec<u8> {
    Sha256::digest(secret.as_bytes()).to_vec()
}

fn hash_password(password: &str) -> Result<String> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return invalid(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        ));
    }
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| Error::Validation(format!("cannot hash password: {e}")))
}

/// Argon2 is deliberately slow (~50 ms, 19 MiB): run it off the async runtime threads.
async fn verify_blocking(password: &str, hash: &str) -> bool {
    let (p, h) = (password.to_string(), hash.to_string());
    tokio::task::spawn_blocking(move || verify_password(&p, &h))
        .await
        .unwrap_or(false)
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| {
        Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok()
    })
}

/// Normalises a login address (trimmed, lowercase) and checks it looks like a real one:
/// `local@domain.tld`, at most 254 characters, no spaces or control characters. Deliberately
/// simple: no e-mail is sent yet, the address only has to be a plausible identifier.
pub fn normalize_email(email: &str) -> Result<String> {
    let e = email.trim().to_lowercase();
    let ok = e.chars().count() <= 254
        && !e.chars().any(|c| c.is_whitespace() || c.is_control())
        && e.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && local.chars().count() <= 64
                && !domain.contains('@')
                && domain.contains('.')
                && domain
                    .split('.')
                    .all(|l| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-'))
                && domain.rsplit('.').next().is_some_and(|tld| {
                    // Letters, or an internationalised TLD in punycode (`xn--p1ai` for .рф).
                    tld.chars().count() >= 2
                        && (tld.chars().all(char::is_alphabetic)
                            || (tld.starts_with("xn--")
                                && tld.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')))
                })
        });
    if ok {
        Ok(e)
    } else {
        invalid("invalid e-mail address")
    }
}

/// Creates the user if needed (with default goals) and sets their password.
pub async fn set_password(pool: &PgPool, email: &str, password: &str) -> Result<Uuid> {
    let email = normalize_email(email)?;
    let hash = hash_password(password)?;
    let id = crate::users::ensure_user(pool, &email).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(id)
        .bind(hash)
        .execute(pool)
        .await?;
    // A new password ends existing browser sessions.
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
}

pub struct Session {
    /// Secret to put in the cookie; never stored.
    pub token: String,
    pub user: User,
    pub expires_at: DateTime<Utc>,
}

/// Returns a new session on a correct address/password, `None` otherwise (same answer, in the
/// same time, for unknown or malformed addresses and wrong passwords).
pub async fn login(pool: &PgPool, email: &str, password: &str) -> Result<Option<Session>> {
    let email = email.trim().to_lowercase();
    let row: Option<(Uuid, String, Option<String>)> =
        sqlx::query_as("SELECT id, email, password_hash FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(pool)
            .await?;
    let Some((id, email, Some(hash))) = row else {
        // Spend the same time as a real check so unknown addresses are not detectable.
        let _ = verify_blocking(password, &DUMMY_HASH).await;
        return Ok(None);
    };
    if !verify_blocking(password, &hash).await {
        return Ok(None);
    }
    let token = secret();
    let expires_at = Utc::now() + Duration::days(SESSION_DAYS);
    sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ($1, $2, $3)")
        .bind(digest(&token))
        .bind(id)
        .bind(expires_at)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE expires_at < now()")
        .execute(pool)
        .await?;
    Ok(Some(Session {
        token,
        user: User { id, email },
        expires_at,
    }))
}

pub async fn session_user(pool: &PgPool, token: &str) -> Result<Option<User>> {
    Ok(sqlx::query_as(
        "SELECT u.id, u.email FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(digest(token))
    .fetch_optional(pool)
    .await?)
}

pub async fn logout(pool: &PgPool, token: &str) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(digest(token))
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ApiToken {
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

/// Changes a user's login address (CLI `set-email`). Sessions and tokens stay valid.
pub async fn set_email(pool: &PgPool, old: &str, new: &str) -> Result<()> {
    let new = normalize_email(new)?;
    let old = old.trim().to_lowercase();
    let done = sqlx::query("UPDATE users SET email = $2 WHERE email = $1")
        .bind(&old)
        .bind(&new)
        .execute(pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                Error::Validation(format!("{new} is already used by another account"))
            }
            e => e.into(),
        })?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Creates an API token. The secret is returned once and cannot be retrieved later.
pub async fn create_token(pool: &PgPool, user: Uuid, name: &str) -> Result<(ApiToken, String)> {
    let name = check_name(name)?;
    let secret = format!("{TOKEN_PREFIX}{}", secret());
    let t = sqlx::query_as(
        "INSERT INTO api_tokens (user_id, name, token_hash) VALUES ($1, $2, $3)
         RETURNING id, name, created_at, last_used_at",
    )
    .bind(user)
    .bind(name)
    .bind(digest(&secret))
    .fetch_one(pool)
    .await?;
    Ok((t, secret))
}

pub async fn list_tokens(pool: &PgPool, user: Uuid) -> Result<Vec<ApiToken>> {
    Ok(sqlx::query_as("SELECT id, name, created_at, last_used_at FROM api_tokens WHERE user_id = $1 ORDER BY created_at")
        .bind(user)
        .fetch_all(pool)
        .await?)
}

pub async fn revoke_token(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let r = sqlx::query("DELETE FROM api_tokens WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Resolves an API token to its user and records its use.
pub async fn token_user(pool: &PgPool, secret: &str) -> Result<Option<User>> {
    if !secret.starts_with(TOKEN_PREFIX) {
        return Ok(None);
    }
    Ok(sqlx::query_as(
        "UPDATE api_tokens t SET last_used_at = now() FROM users u
         WHERE t.token_hash = $1 AND u.id = t.user_id RETURNING u.id, u.email",
    )
    .bind(digest(secret))
    .fetch_optional(pool)
    .await?)
}
