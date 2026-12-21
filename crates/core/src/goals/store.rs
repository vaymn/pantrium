//! The only SQL on the `goals` table (one row per user, created with the account). Everything
//! that changes the goals goes through here, so the columns are listed once.

use sqlx::PgExecutor;
use uuid::Uuid;

use super::Goals;
use crate::db::Lock;
use crate::error::{Error, Result};
use crate::model::Macros;

const COLUMNS: &str = "kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust";

/// The default goals of a new account (no-op when it has them).
pub(crate) async fn create(db: impl PgExecutor<'_>, user: Uuid) -> Result<()> {
    sqlx::query("INSERT INTO goals (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

/// The user's goals, optionally locking the row for the rest of the transaction.
pub(crate) async fn read(db: impl PgExecutor<'_>, user: Uuid, lock: Lock) -> Result<Goals> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM goals WHERE user_id = $1{}",
        lock.sql()
    ))
    .bind(user)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

/// Every column.
pub(crate) async fn write(db: impl PgExecutor<'_>, user: Uuid, g: &Goals) -> Result<()> {
    sqlx::query(
        "UPDATE goals SET kcal = $2, protein = $3, carbs = $4, fat = $5, weight_kg = $6,
         sport_in_goal = $7, auto_adjust = $8 WHERE user_id = $1",
    )
    .bind(user)
    .bind(g.kcal)
    .bind(g.protein)
    .bind(g.carbs)
    .bind(g.fat)
    .bind(g.weight_kg)
    .bind(g.sport_in_goal)
    .bind(g.auto_adjust)
    .execute(db)
    .await?;
    Ok(())
}

/// The daily targets and where sport is counted; returns the whole row.
pub(crate) async fn set_targets(
    db: impl PgExecutor<'_>,
    user: Uuid,
    m: Macros,
    sport_in_goal: bool,
) -> Result<Goals> {
    sqlx::query_as(&format!(
        "UPDATE goals SET kcal = $2, protein = $3, carbs = $4, fat = $5, sport_in_goal = $6
         WHERE user_id = $1 RETURNING {COLUMNS}"
    ))
    .bind(user)
    .bind(m.kcal)
    .bind(m.protein)
    .bind(m.carbs)
    .bind(m.fat)
    .bind(sport_in_goal)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

/// The body weight (it follows the weigh-in trend).
pub(crate) async fn set_weight(db: impl PgExecutor<'_>, user: Uuid, kg: Option<f64>) -> Result<()> {
    sqlx::query("UPDATE goals SET weight_kg = $2 WHERE user_id = $1")
        .bind(user)
        .bind(kg)
        .execute(db)
        .await?;
    Ok(())
}
