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
const MIN_PASSWORD_LEN: usize = 10;
const MAX_PASSWORD_LEN: usize = 128;
/// Longest first or last name.
const MAX_NAME_LEN: usize = 80;

/// Lowest zxcvbn score accepted (0–4): 3 = "safely unguessable" (about 10^8 guesses), which
/// refuses common passwords, dictionary words, keyboard walks and dates, among others.
const MIN_PASSWORD_SCORE: u8 = 3;

/// A real hash to verify against when the user does not exist (constant-time-ish login).
static DUMMY_HASH: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"pantrium-dummy-password")
        .map(|h| h.to_string())
        .unwrap_or_default()
});

pub(crate) fn secret() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn digest(secret: &str) -> Vec<u8> {
    Sha256::digest(secret.as_bytes()).to_vec()
}

/// Rules for a new password (signup, change, CLI). The messages are shown as is to the user,
/// hence in French. No composition rules: length and a zxcvbn strength score matter more.
pub fn check_password(password: &str, email: &str) -> Result<()> {
    let n = password.chars().count();
    if n < MIN_PASSWORD_LEN {
        return invalid(format!(
            "Le mot de passe doit faire au moins {MIN_PASSWORD_LEN} caractères."
        ));
    }
    if n > MAX_PASSWORD_LEN {
        return invalid(format!(
            "Le mot de passe doit faire au plus {MAX_PASSWORD_LEN} caractères."
        ));
    }
    let lower = password.to_lowercase();
    let email = email.trim().to_lowercase();
    let local = email.split('@').next().unwrap_or_default();
    if lower == email || (!local.is_empty() && lower == local) {
        return invalid("Le mot de passe ne doit pas reprendre l'adresse e-mail.");
    }
    // The address is passed as a user input so that variations of it score low too.
    let score: u8 = zxcvbn::zxcvbn(password, &[email.as_str(), local])
        .score()
        .into();
    if score < MIN_PASSWORD_SCORE {
        return invalid(
            "Ce mot de passe est trop facile à deviner : allonge-le ou mélange des mots sans rapport.",
        );
    }
    Ok(())
}

pub(crate) fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| Error::Internal(format!("cannot hash password: {e}")))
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
    check_password(password, &email)?;
    let hash = hash_password(password)?;
    let id = crate::users::ensure_user(pool, &email).await?;
    sqlx::query("UPDATE users SET password_hash = $2, must_change_password = false WHERE id = $1")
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
    /// Optional, separate from the login address.
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// Administrators manage accounts (#144), never their data.
    pub is_admin: bool,
    /// Set by an admin password reset: everything but changing it is refused until then.
    pub must_change_password: bool,
}

/// The `User` columns, for a query aliasing `users` as `u`.
const USER_COLUMNS: &str =
    "u.id, u.email, u.first_name, u.last_name, u.role = 'admin' AS is_admin, u.must_change_password";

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
    let row: Option<(Option<String>, bool)> =
        sqlx::query_as("SELECT password_hash, disabled_at IS NOT NULL FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(pool)
            .await?;
    let Some((Some(hash), disabled)) = row else {
        // Spend the same time as a real check so unknown addresses are not detectable.
        let _ = verify_blocking(password, &DUMMY_HASH).await;
        return Ok(None);
    };
    // A disabled account gets the same answer as a wrong password, after the same work.
    if !verify_blocking(password, &hash).await || disabled {
        return Ok(None);
    }
    // Disabled in the meantime: no session.
    let Some(user) = sqlx::query_as::<_, User>(&format!(
        "UPDATE users u SET last_login_at = now() WHERE email = $1 AND disabled_at IS NULL
         RETURNING {USER_COLUMNS}"
    ))
    .bind(&email)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let mut conn = pool.acquire().await?;
    Ok(Some(new_session(&mut conn, user).await?))
}

/// Opens a new session (a fresh random secret every time: never reused). Takes a connection so
/// signup can open it in the transaction that creates the account.
async fn new_session(conn: &mut sqlx::PgConnection, user: User) -> Result<Session> {
    let token = secret();
    let expires_at = Utc::now() + Duration::days(SESSION_DAYS);
    sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ($1, $2, $3)")
        .bind(digest(&token))
        .bind(user.id)
        .bind(expires_at)
        .execute(&mut *conn)
        .await?;
    Ok(Session {
        token,
        user,
        expires_at,
    })
}

/// Deletes the expired sessions of every user and returns how many (scheduled job). Only
/// housekeeping: [`session_user`] refuses an expired session whether it is still stored or not.
pub async fn purge_sessions(pool: &PgPool) -> Result<u64> {
    Ok(sqlx::query("DELETE FROM sessions WHERE expires_at < now()")
        .execute(pool)
        .await?
        .rows_affected())
}

/// A new account, as typed on the signup page.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAccount {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub first_name: Option<String>,
    #[serde(default)]
    pub last_name: Option<String>,
}

/// An optional name: trimmed, empty = none, at most `MAX_NAME_LEN` characters.
pub fn clean_name(name: Option<&str>) -> Result<Option<String>> {
    let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if n.chars().count() > MAX_NAME_LEN {
        return invalid(format!("Un nom fait au plus {MAX_NAME_LEN} caractères."));
    }
    Ok(Some(n.to_string()))
}

/// A `NewAccount` that passed every check that needs no database (`NewAccount::validate`).
pub struct ValidAccount {
    email: String,
    password: String,
    first_name: Option<String>,
    last_name: Option<String>,
}

impl NewAccount {
    /// Address, password rules and names, before anything touches the database: the signup
    /// throttling only counts the attempts that get past this.
    pub fn validate(&self) -> Result<ValidAccount> {
        let email = normalize_email(&self.email)
            .map_err(|_| Error::Validation("Adresse e-mail invalide.".into()))?;
        check_password(&self.password, &email)?;
        Ok(ValidAccount {
            first_name: clean_name(self.first_name.as_deref())?,
            last_name: clean_name(self.last_name.as_deref())?,
            password: self.password.clone(),
            email,
        })
    }
}

/// Creates an account (with default goals) and opens its first session, in one transaction.
/// `Conflict` when the address is taken.
pub async fn signup(pool: &PgPool, a: &ValidAccount) -> Result<Session> {
    let (email, first, last) = (a.email.clone(), &a.first_name, &a.last_name);
    // Argon2 is slow on purpose: off the async runtime threads.
    let p = a.password.clone();
    let hash = tokio::task::spawn_blocking(move || hash_password(&p))
        .await
        .map_err(|e| Error::Internal(format!("password hashing task: {e}")))??;
    let mut tx = pool.begin().await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, first_name, last_name) VALUES ($1, $2, $3, $4)
         ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(&email)
    .bind(hash)
    .bind(first)
    .bind(last)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = id else {
        return Err(Error::Conflict(
            "Un compte existe déjà avec cette adresse.".into(),
        ));
    };
    crate::goals::store::create(&mut *tx, id).await?;
    let user = User {
        id,
        email,
        first_name: first.clone(),
        last_name: last.clone(),
        is_admin: false,
        must_change_password: false,
    };
    let session = new_session(&mut tx, user).await?;
    tx.commit().await?;
    Ok(session)
}

/// Names to change: absent = unchanged; `null` or empty = cleared.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamesPatch {
    #[serde(default, deserialize_with = "crate::model::nullable")]
    pub first_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::model::nullable")]
    pub last_name: Option<Option<String>>,
}

/// Changes the first and last name; returns the updated user.
pub async fn update_names(pool: &PgPool, user: Uuid, p: NamesPatch) -> Result<User> {
    let first = p.first_name.map(|n| clean_name(n.as_deref())).transpose()?;
    let last = p.last_name.map(|n| clean_name(n.as_deref())).transpose()?;
    sqlx::query_as(&format!(
        "UPDATE users u SET
            first_name = CASE WHEN $2 THEN $3 ELSE first_name END,
            last_name = CASE WHEN $4 THEN $5 ELSE last_name END
         WHERE id = $1 RETURNING {USER_COLUMNS}"
    ))
    .bind(user)
    .bind(first.is_some())
    .bind(first.flatten())
    .bind(last.is_some())
    .bind(last.flatten())
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound)
}

/// Why a password change was refused, so the caller can throttle wrong current passwords.
pub enum PasswordChange {
    Done,
    WrongCurrent,
}

/// Changes the password after checking the current one. Every other browser session of the
/// user is closed; `keep` (the caller's own session secret, if any) stays open. API tokens are
/// left alone: they survive password changes by design.
pub async fn change_password(
    pool: &PgPool,
    user: Uuid,
    current: &str,
    new: &str,
    keep: Option<&str>,
) -> Result<PasswordChange> {
    let (email, hash): (String, Option<String>) =
        sqlx::query_as("SELECT email, password_hash FROM users WHERE id = $1")
            .bind(user)
            .fetch_optional(pool)
            .await?
            .ok_or(Error::NotFound)?;
    let ok = match &hash {
        Some(h) => verify_blocking(current, h).await,
        None => {
            let _ = verify_blocking(current, &DUMMY_HASH).await;
            false
        }
    };
    if !ok {
        return Ok(PasswordChange::WrongCurrent);
    }
    check_password(new, &email)?;
    let p = new.to_string();
    let hash = tokio::task::spawn_blocking(move || hash_password(&p))
        .await
        .map_err(|e| Error::Internal(format!("password hashing task: {e}")))??;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2, must_change_password = false WHERE id = $1")
        .bind(user)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM sessions WHERE user_id = $1 AND ($2::bytea IS NULL OR token_hash <> $2)",
    )
    .bind(user)
    .bind(keep.map(digest))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(PasswordChange::Done)
}

pub async fn session_user(pool: &PgPool, token: &str) -> Result<Option<User>> {
    // A disabled account's sessions are refused, not deleted: they work again once enabled.
    Ok(sqlx::query_as(&format!(
        "SELECT {USER_COLUMNS} FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.expires_at > now() AND u.disabled_at IS NULL"
    ))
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

/// Renames a token of this user (1 to 80 characters, trimmed). Its secret is unchanged.
pub async fn rename_token(pool: &PgPool, user: Uuid, id: Uuid, name: &str) -> Result<ApiToken> {
    let name = check_name(name)?;
    sqlx::query_as(
        "UPDATE api_tokens SET name = $3 WHERE user_id = $1 AND id = $2
         RETURNING id, name, created_at, last_used_at",
    )
    .bind(user)
    .bind(id)
    .bind(name)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound)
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
    // Same for tokens: refused while the account is disabled.
    Ok(sqlx::query_as(&format!(
        "UPDATE api_tokens t SET last_used_at = now() FROM users u
         WHERE t.token_hash = $1 AND u.id = t.user_id AND u.disabled_at IS NULL
         RETURNING {USER_COLUMNS}"
    ))
    .bind(digest(secret))
    .fetch_optional(pool)
    .await?)
}
