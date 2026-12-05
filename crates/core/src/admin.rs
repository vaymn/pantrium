//! Account administration (#144). An admin sees and manages accounts, never their data: the only
//! fields exposed are those of `Account`. Every action runs in one transaction, with the target
//! and the admins locked, and refuses to act on the admin themselves or to leave no active admin.
//! The server logs each action (who, what, on which account; never a secret).

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::auth::{hash_password, normalize_email};
use crate::error::{invalid, Error, Result};

/// What an admin sees of an account, and nothing else.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Account {
    pub id: Uuid,
    pub email: String,
    pub created_at: DateTime<Utc>,
    pub last_login_at: Option<DateTime<Utc>>,
    /// `active`, `disabled` or `anonymized`.
    pub state: String,
    /// `user` or `admin`.
    pub role: String,
}

const ACCOUNT_COLUMNS: &str = "id, email, created_at, last_login_at,
    CASE WHEN anonymized_at IS NOT NULL THEN 'anonymized'
         WHEN disabled_at IS NOT NULL THEN 'disabled'
         ELSE 'active' END AS state,
    role";

pub async fn list(pool: &PgPool) -> Result<Vec<Account>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ACCOUNT_COLUMNS} FROM users ORDER BY created_at, email"
    ))
    .fetch_all(pool)
    .await?)
}

async fn account(tx: &mut Transaction<'_, Postgres>, id: Uuid) -> Result<Account> {
    sqlx::query_as(&format!(
        "SELECT {ACCOUNT_COLUMNS} FROM users WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(Error::NotFound)
}

/// Starts an action on `target` by `admin`: locks the admins and the target, refuses acting on
/// oneself (`self_message`), and, for actions that take an account out (`removes`), leaving no
/// other active admin.
async fn begin(
    pool: &PgPool,
    admin: Uuid,
    target: Uuid,
    self_message: &str,
    removes: bool,
) -> Result<(Transaction<'static, Postgres>, Account)> {
    if admin == target {
        return invalid(self_message);
    }
    let mut tx = pool.begin().await?;
    // Same lock order for every action: admins first, then the target.
    sqlx::query("SELECT id FROM users WHERE role = 'admin' ORDER BY id FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    let a = account(&mut tx, target).await?;
    // Through the API the acting admin is active and never the target, so this cannot trigger
    // there (the self check above does the work); it protects every other caller of the core.
    if removes && a.role == "admin" {
        let others: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM users WHERE role = 'admin' AND disabled_at IS NULL AND id <> $1",
        )
        .bind(target)
        .fetch_one(&mut *tx)
        .await?;
        if others == 0 {
            return invalid("Il doit rester au moins un administrateur actif.");
        }
    }
    Ok((tx, a))
}

fn not_anonymized(a: &Account) -> Result<()> {
    if a.state == "anonymized" {
        return invalid("Ce compte est anonymisé.");
    }
    Ok(())
}

/// A temporary password, easy to read out: 4 groups of 4 letters and digits without look-alikes
/// (31 symbols, about 79 bits), drawn without modulo bias.
fn temporary_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    // Bytes below the largest multiple of 31 only (248), so every symbol is equally likely.
    let limit = (256 / ALPHABET.len() * ALPHABET.len()) as u8;
    let mut chars = Vec::with_capacity(16);
    while chars.len() < 16 {
        for b in Uuid::new_v4().into_bytes() {
            if b < limit && chars.len() < 16 {
                chars.push(ALPHABET[b as usize % ALPHABET.len()] as char);
            }
        }
    }
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Resets the password to a temporary one, returned once: every session and API token of the
/// account is deleted, and the user must choose a new password at the next login.
pub async fn reset_password(pool: &PgPool, admin: Uuid, target: Uuid) -> Result<String> {
    let password = temporary_password();
    let p = password.clone();
    let hash = tokio::task::spawn_blocking(move || hash_password(&p))
        .await
        .map_err(|e| Error::Internal(format!("password hashing task: {e}")))??;
    let (mut tx, a) = begin(
        pool,
        admin,
        target,
        "Change ton propre mot de passe depuis ton profil.",
        false,
    )
    .await?;
    not_anonymized(&a)?;
    sqlx::query("UPDATE users SET password_hash = $2, must_change_password = true WHERE id = $1")
        .bind(target)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    delete_access(&mut tx, target).await?;
    tx.commit().await?;
    Ok(password)
}

async fn delete_access(tx: &mut Transaction<'_, Postgres>, target: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(target)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM api_tokens WHERE user_id = $1")
        .bind(target)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Disables the account: no login, its sessions and tokens are refused (kept for enabling).
pub async fn disable(pool: &PgPool, admin: Uuid, target: Uuid) -> Result<Account> {
    let (mut tx, _) = begin(
        pool,
        admin,
        target,
        "Tu ne peux pas désactiver ton propre compte.",
        true,
    )
    .await?;
    sqlx::query("UPDATE users SET disabled_at = coalesce(disabled_at, now()) WHERE id = $1")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    let a = account(&mut tx, target).await?;
    tx.commit().await?;
    Ok(a)
}

/// Enables a disabled account again (not an anonymised one).
pub async fn enable(pool: &PgPool, admin: Uuid, target: Uuid) -> Result<Account> {
    let (mut tx, a) = begin(pool, admin, target, "Ton compte est déjà actif.", false).await?;
    not_anonymized(&a)?;
    sqlx::query("UPDATE users SET disabled_at = NULL WHERE id = $1")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    let a = account(&mut tx, target).await?;
    tx.commit().await?;
    Ok(a)
}

/// Removes every identifying piece of the account, irreversibly: the address becomes
/// `anonyme-<id>@invalid`, names and questionnaire answers are erased, password, sessions and
/// tokens are deleted, the account is disabled. The nutrition data stays, detached.
pub async fn anonymize(pool: &PgPool, admin: Uuid, target: Uuid) -> Result<Account> {
    let (mut tx, a) = begin(
        pool,
        admin,
        target,
        "Tu ne peux pas anonymiser ton propre compte.",
        true,
    )
    .await?;
    not_anonymized(&a)?;
    sqlx::query(
        "UPDATE users SET email = 'anonyme-' || id || '@invalid', first_name = NULL,
            last_name = NULL, password_hash = NULL, role = 'user', must_change_password = false,
            disabled_at = coalesce(disabled_at, now()), anonymized_at = now()
         WHERE id = $1",
    )
    .bind(target)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM profiles WHERE user_id = $1")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    delete_access(&mut tx, target).await?;
    let a = account(&mut tx, target).await?;
    tx.commit().await?;
    Ok(a)
}

/// Deletes the account and all its data (cascade), irreversibly. `confirm` must repeat the
/// account's address.
pub async fn delete(pool: &PgPool, admin: Uuid, target: Uuid, confirm: &str) -> Result<()> {
    let (mut tx, a) = begin(
        pool,
        admin,
        target,
        "Tu ne peux pas supprimer ton propre compte.",
        true,
    )
    .await?;
    if confirm.trim().to_lowercase() != a.email.to_lowercase() {
        return invalid("Retape l'adresse exacte du compte pour confirmer.");
    }
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Makes an existing account an administrator (CLI `set-admin`).
pub async fn set_admin(pool: &PgPool, email: &str) -> Result<()> {
    let email = normalize_email(email)?;
    let r =
        sqlx::query("UPDATE users SET role = 'admin' WHERE email = $1 AND anonymized_at IS NULL")
            .bind(&email)
            .execute(pool)
            .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}
