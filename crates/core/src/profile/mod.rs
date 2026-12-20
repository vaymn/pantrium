//! Onboarding questionnaire (#119): answers, the proposed goals (see [`estimate`]) and their
//! storage.

mod estimate;

pub use estimate::*;

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Profile {
    /// Last saved answers, if any.
    pub answers: Option<Answers>,
    /// The onboarding banner was dismissed ("Plus tard").
    pub dismissed: bool,
}

pub async fn get(pool: &PgPool, user: Uuid) -> Result<Profile> {
    let row: Option<(Option<sqlx::types::Json<Answers>>, bool)> =
        sqlx::query_as("SELECT answers, dismissed FROM profiles WHERE user_id = $1")
            .bind(user)
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        Some((answers, dismissed)) => Profile {
            answers: answers.map(|a| a.0),
            dismissed,
        },
        None => Profile {
            answers: None,
            dismissed: false,
        },
    })
}

pub async fn dismiss(pool: &PgPool, user: Uuid) -> Result<Profile> {
    sqlx::query(
        "INSERT INTO profiles (user_id, dismissed) VALUES ($1, true)
         ON CONFLICT (user_id) DO UPDATE SET dismissed = true",
    )
    .bind(user)
    .execute(pool)
    .await?;
    get(pool, user).await
}

/// Saves the answers without touching the goals (the profile page; a recalculation is then
/// proposed through `estimate` and only `apply` changes the goals). The weight is the goals'
/// one when known, since it follows the weigh-ins: the profile never becomes a second source.
pub async fn save_answers(
    pool: &PgPool,
    user: Uuid,
    mut answers: Answers,
    today: NaiveDate,
) -> Result<Profile> {
    // One transaction: the weight read is the one saved, even if a weigh-in comes in between.
    let mut tx = pool.begin().await?;
    let weight: Option<f64> =
        sqlx::query_scalar("SELECT weight_kg FROM goals WHERE user_id = $1 FOR SHARE")
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
    if let Some(w) = weight {
        answers.weight_kg = w;
    }
    estimate(&answers, today)?;
    sqlx::query(
        "INSERT INTO profiles (user_id, answers, updated_at) VALUES ($1, $2, now())
         ON CONFLICT (user_id) DO UPDATE SET answers = $2, updated_at = now()",
    )
    .bind(user)
    .bind(sqlx::types::Json(&answers))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, user).await
}

/// What the user saves after reviewing the proposal: the answers, and the goals they kept
/// (possibly edited by hand).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Apply {
    pub answers: Answers,
    /// Daily energy goal, in kcal.
    pub kcal: f64,
    /// Daily protein goal, in grams.
    pub protein: f64,
    /// Daily carbohydrate goal, in grams.
    pub carbs: f64,
    /// Daily fat goal, in grams.
    pub fat: f64,
}

/// Saves the answers and the goals in one transaction (goals, weight and whether sport is in
/// the goal, which turns the activity bonus off).
pub async fn apply(
    pool: &PgPool,
    user: Uuid,
    p: Apply,
    today: NaiveDate,
) -> Result<crate::goals::Goals> {
    let e = estimate(&p.answers, today)?;
    let amount = crate::goals::check_goal;
    let (kcal, protein, carbs, fat) = (
        amount("kcal", p.kcal)?,
        amount("protein", p.protein)?,
        amount("carbs", p.carbs)?,
        amount("fat", p.fat)?,
    );
    let mut tx = pool.begin().await?;
    let g = write(
        &mut tx,
        user,
        &p.answers,
        [kcal, protein, carbs, fat],
        e.sport_in_goal,
    )
    .await?;
    tx.commit().await?;
    Ok(g)
}

/// Writes answers and goals (checked by the caller) inside the caller's transaction.
pub(crate) async fn write(
    tx: &mut sqlx::PgConnection,
    user: Uuid,
    answers: &Answers,
    [kcal, protein, carbs, fat]: [f64; 4],
    sport_in_goal: bool,
) -> Result<crate::goals::Goals> {
    sqlx::query(
        "INSERT INTO profiles (user_id, answers, updated_at) VALUES ($1, $2, now())
         ON CONFLICT (user_id) DO UPDATE SET answers = $2, updated_at = now()",
    )
    .bind(user)
    .bind(sqlx::types::Json(answers))
    .execute(&mut *tx)
    .await?;
    let g: crate::goals::Goals = sqlx::query_as(
        "UPDATE goals SET kcal = $2, protein = $3, carbs = $4, fat = $5, weight_kg = $6, sport_in_goal = $7
         WHERE user_id = $1 RETURNING kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust",
    )
    .bind(user)
    .bind(kcal)
    .bind(protein)
    .bind(carbs)
    .bind(fat)
    .bind(answers.weight_kg)
    .bind(sport_in_goal)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    Ok(g)
}
