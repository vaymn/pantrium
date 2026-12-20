//! Weigh-ins and the expenditure they reveal (#124).
//!
//! - one weigh-in per day (the last one replaces it); the day's weight varies by ±1 kg with
//!   water, so what counts is the **trend**: the mean of the weigh-ins of the last 7 days;
//! - after at least 14 days between the first and last weigh-in, with meals logged on most days,
//!   the **observed expenditure** = average intake − weight change × 7 700 kcal/kg, the weight
//!   change being the least-squares slope of the weigh-ins (less noisy than two end points);
//! - compared with the questionnaire's estimate (#119), it may **propose** a new personal
//!   adjustment, one 5 % step at a time (smoothed), never applied without the user's agreement.

mod analysis;

pub use analysis::*;

use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::model::clean_note;
use crate::{goals, measurements, profile, summary};

#[derive(Debug, Clone, Serialize, sqlx::FromRow, PartialEq)]
pub struct Weight {
    pub day: NaiveDate,
    /// Body weight, in kg.
    pub kg: f64,
    pub note: Option<String>,
}

/// A weigh-in with the 7-day trend at that day.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WeightPoint {
    pub day: NaiveDate,
    pub kg: f64,
    pub note: Option<String>,
    /// Mean of the weigh-ins of the 7 days ending that day, in kg.
    pub trend: f64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewWeight {
    /// Day of the weigh-in, YYYY-MM-DD; defaults to today. A second weigh-in the same day replaces it.
    #[serde(default)]
    pub day: Option<NaiveDate>,
    /// Body weight, in kg.
    pub kg: f64,
    /// e.g. "le matin à jeun".
    #[serde(default)]
    pub note: Option<String>,
}

pub(crate) fn check_kg(kg: f64) -> Result<f64> {
    // Same range as the questionnaire (the goals' weight follows the trend).
    if kg.is_finite() && (30.0..=300.0).contains(&kg) {
        Ok((kg * 10.0).round() / 10.0)
    } else {
        Err(Error::Validation("poids : entre 30 et 300 kg".into()))
    }
}
pub async fn log(pool: &PgPool, user: Uuid, day: NaiveDate, w: NewWeight) -> Result<Weight> {
    let kg = check_kg(w.kg)?;
    // `day` is today: no weigh-in in the future (it would become the latest trend).
    let today = day;
    let day = w.day.unwrap_or(today);
    if day > today {
        return Err(Error::Validation("pas de pesée dans le futur".into()));
    }
    // The weigh-in and the goal weight it moves are saved together.
    let mut tx = pool.begin().await?;
    let saved: Weight = sqlx::query_as(
        "INSERT INTO weights (user_id, day, kg, note) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id, day) DO UPDATE SET kg = $3, note = $4
         RETURNING day, kg, note",
    )
    .bind(user)
    .bind(day)
    .bind(kg)
    .bind(clean_note(w.note))
    .fetch_one(&mut *tx)
    .await?;
    sync_goal_weight(&mut tx, user).await?;
    tx.commit().await?;
    // A new trend may move the goals (when the user turned automatic adjustments on).
    crate::adjust::after_write(pool, user, today).await;
    Ok(saved)
}

pub async fn delete(pool: &PgPool, user: Uuid, day: NaiveDate) -> Result<()> {
    let mut tx = pool.begin().await?;
    let r = sqlx::query("DELETE FROM weights WHERE user_id = $1 AND day = $2")
        .bind(user)
        .bind(day)
        .execute(&mut *tx)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    sync_goal_weight(&mut tx, user).await?;
    tx.commit().await?;
    Ok(())
}

async fn between(
    db: impl PgExecutor<'_>,
    user: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Weight>> {
    Ok(sqlx::query_as(
        "SELECT day, kg, note FROM weights WHERE user_id = $1 AND day BETWEEN $2 AND $3 ORDER BY day",
    )
    .bind(user)
    .bind(from)
    .bind(to)
    .fetch_all(db)
    .await?)
}

/// Weigh-ins between two days with their trend (computed from the week before `from` too).
pub async fn list(
    pool: &PgPool,
    user: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<WeightPoint>> {
    if to < from {
        return Err(Error::Validation("`to` must not be before `from`".into()));
    }
    let ws = between(
        pool,
        user,
        from - chrono::Duration::days(TREND_DAYS - 1),
        to,
    )
    .await?;
    Ok(trend(&ws).into_iter().filter(|p| p.day >= from).collect())
}

/// The latest trend, used as the body weight of the goals (activity estimates, questionnaire).
async fn latest_trend(conn: &mut PgConnection, user: Uuid) -> Result<Option<WeightPoint>> {
    let (last,): (Option<NaiveDate>,) =
        sqlx::query_as("SELECT max(day) FROM weights WHERE user_id = $1")
            .bind(user)
            .fetch_one(&mut *conn)
            .await?;
    let Some(day) = last else { return Ok(None) };
    let ws = between(
        conn,
        user,
        day - chrono::Duration::days(TREND_DAYS - 1),
        day,
    )
    .await?;
    Ok(trend(&ws).pop())
}

async fn sync_goal_weight(conn: &mut PgConnection, user: Uuid) -> Result<()> {
    if let Some(t) = latest_trend(&mut *conn, user).await? {
        sqlx::query("UPDATE goals SET weight_kg = $2 WHERE user_id = $1")
            .bind(user)
            .bind(t.trend)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}
/// Observed vs estimated expenditure over the last 28 days, and a proposal if they differ:
/// loads what [`analysis::observe`] needs.
pub async fn expenditure(pool: &PgPool, user: Uuid, today: NaiveDate) -> Result<Expenditure> {
    let start = today - chrono::Duration::days(WINDOW_DAYS - 1);
    let ws = between(pool, user, start, today).await?;
    let trend_kg = latest_trend(&mut *pool.acquire().await?, user)
        .await?
        .map(|t| t.trend);
    let answers = profile::get(pool, user).await?.answers;
    let goals = goals::get(pool, user).await?;
    let days = match (ws.first(), ws.last()) {
        (Some(first), Some(last)) => summary::range(pool, user, first.day, last.day).await?,
        _ => Vec::new(),
    };
    Ok(analysis::observe(Observation {
        weigh_ins: &ws,
        days: &days,
        trend_kg,
        answers,
        body_fat_trend: measurements::body_fat_trend(pool, user, today).await?,
        goal_kcal: goals.kcal,
        sport_in_goal: goals.sport_in_goal,
        today,
    }))
}
