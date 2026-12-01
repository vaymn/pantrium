use sqlx::PgPool;
use uuid::Uuid;

use crate::Result;

/// Returns the id of the user with this login, creating it (with default goals) if needed.
/// The login is stored as given: callers taking an address from outside normalise it first
/// (`auth::normalize_email`).
pub async fn ensure_user(pool: &PgPool, email: &str) -> Result<Uuid> {
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email) VALUES ($1)
         ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email
         RETURNING id",
    )
    .bind(email)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO goals (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// The id of the user with this login, if any.
pub async fn find(pool: &PgPool, email: &str) -> Result<Option<Uuid>> {
    Ok(sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(pool)
        .await?)
}
