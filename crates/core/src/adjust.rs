//! Goals applied automatically from the trends (#194), an opt-in setting (`goals.auto_adjust`).
//!
//! - what is applied is the update of [`crate::weights::analysis::GoalUpdate`] (#193): the saved
//!   answers with the weight and body fat trends, when they move the kcal goal by 50 or more;
//!   the personal adjustment proposed by the observed expenditure is **never** applied by itself
//!   (when there is one, there is no update);
//! - at most once every 7 days, counted from the last adjustment or from its undoing;
//! - run when the day is read (app day view, MCP `day_summary`) and after a weigh-in or a body
//!   fat reading, once it is committed and best-effort ([`after_write`]): no background task.
//!   The goals row is locked (`FOR UPDATE`) and the 7-day rule checked again under the lock, so
//!   two reads at once apply it once;
//! - each adjustment is logged with the goals and answers before, shown to the user until seen,
//!   and can be undone while the goals are still the ones it set.

use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::types::Json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::goals::Goals;
use crate::model::Macros;
use crate::profile::{self, Answers};

/// Days between two automatic adjustments (or after undoing one).
pub const EVERY_DAYS: i64 = 7;

#[derive(Debug, Clone, Serialize, JsonSchema, sqlx::FromRow, PartialEq)]
pub struct Adjustment {
    pub id: Uuid,
    /// Day of the adjustment.
    pub day: NaiveDate,
    pub at: DateTime<Utc>,
    /// Daily goals before and after (kcal, protein, carbs, fat).
    #[schemars(with = "Macros")]
    pub goals_before: Json<Macros>,
    #[schemars(with = "Macros")]
    pub goals_after: Json<Macros>,
    /// Weight trend used, in kg.
    pub weight_kg: Option<f64>,
    /// Body fat trend used, in %.
    pub body_fat_pct: Option<f64>,
    /// Day it was undone, if it was.
    pub undone_on: Option<NaiveDate>,
    /// When the user acknowledged it in the app.
    pub seen_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str =
    "id, day, at, goals_before, goals_after, weight_kg, body_fat_pct, undone_on, seen_at";

/// Applies the recomputed goals when the setting is on, the last adjustment (or its undoing) is
/// 7 days old or more and there is an update. Returns the adjustment made, if any.
pub async fn run(pool: &PgPool, user: Uuid, today: NaiveDate) -> Result<Option<Adjustment>> {
    let (on,): (bool,) = sqlx::query_as("SELECT auto_adjust FROM goals WHERE user_id = $1")
        .bind(user)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound)?;
    if !on || too_soon(pool, user, today).await? {
        return Ok(None);
    }
    let Some(update) = crate::weights::expenditure(pool, user, today).await?.update else {
        return Ok(None);
    };
    let mut tx = pool.begin().await?;
    let cur: Goals = sqlx::query_as(
        "SELECT kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust FROM goals
         WHERE user_id = $1 FOR UPDATE",
    )
    .bind(user)
    .fetch_one(&mut *tx)
    .await?;
    // Checked again under the lock: another request may have adjusted (or the user changed the
    // setting or the goals) since.
    if !cur.auto_adjust || too_soon(&mut *tx, user, today).await? {
        return Ok(None);
    }
    let e = &update.estimate;
    if (e.kcal - cur.kcal).abs() < crate::weights::UPDATE_MIN_KCAL {
        return Ok(None);
    }
    let before: Option<Answers> = sqlx::query_as::<_, (Option<Json<Answers>>,)>(
        "SELECT answers FROM profiles WHERE user_id = $1",
    )
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?
    .and_then(|(a,)| a.map(|a| a.0));
    let after = Macros {
        kcal: e.kcal,
        protein: e.protein,
        carbs: e.carbs,
        fat: e.fat,
    };
    profile::write(
        &mut tx,
        user,
        &update.answers,
        [after.kcal, after.protein, after.carbs, after.fat],
        e.sport_in_goal,
    )
    .await?;
    let a: Adjustment = sqlx::query_as(&format!(
        "INSERT INTO goal_adjustments (user_id, day, goals_before, goals_after, answers_before, weight_kg, body_fat_pct, sport_in_goal_before)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {COLUMNS}"
    ))
    .bind(user)
    .bind(today)
    .bind(Json(cur.macros()))
    .bind(Json(after))
    .bind(before.map(Json))
    .bind(update.answers.weight_kg)
    .bind(update.answers.body_fat_pct)
    .bind(cur.sport_in_goal)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(a))
}

/// The last adjustment, or its undoing, is less than 7 days old.
async fn too_soon(db: impl sqlx::PgExecutor<'_>, user: Uuid, today: NaiveDate) -> Result<bool> {
    let (last,): (Option<NaiveDate>,) = sqlx::query_as(
        "SELECT max(greatest(day, coalesce(undone_on, day))) FROM goal_adjustments WHERE user_id = $1",
    )
    .bind(user)
    .fetch_one(db)
    .await?;
    Ok(last.is_some_and(|d| (today - d).num_days() < EVERY_DAYS))
}

/// The day's summary as the app and the agent read it: runs the automatic adjustment first,
/// then tells the latest one not acknowledged yet.
pub async fn day(
    pool: &PgPool,
    user: Uuid,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<crate::summary::DaySummary> {
    run(pool, user, today).await?;
    let mut s = crate::summary::day(pool, user, day).await?;
    s.goals_adjusted = pending(pool, user, today).await?;
    Ok(s)
}

/// After a weigh-in or a body fat reading, already committed: a failure here is logged, never
/// reported as a failure of the write.
pub async fn after_write(pool: &PgPool, user: Uuid, today: NaiveDate) {
    if let Err(e) = run(pool, user, today).await {
        tracing::warn!("automatic goal adjustment failed: {e}");
    }
}

/// Recent adjustments, newest first.
pub async fn list(pool: &PgPool, user: Uuid) -> Result<Vec<Adjustment>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM goal_adjustments WHERE user_id = $1 ORDER BY at DESC LIMIT 20"
    ))
    .bind(user)
    .fetch_all(pool)
    .await?)
}

/// The latest adjustment the user has not acknowledged, not undone, of the last 7 days: what
/// the day view and `day_summary` tell.
pub async fn pending(pool: &PgPool, user: Uuid, today: NaiveDate) -> Result<Option<Adjustment>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM goal_adjustments
         WHERE user_id = $1 AND seen_at IS NULL AND undone_on IS NULL AND day > $2
         ORDER BY at DESC LIMIT 1"
    ))
    .bind(user)
    .bind(today - chrono::Duration::days(EVERY_DAYS))
    .fetch_optional(pool)
    .await?)
}

/// The user saw it ("OK").
pub async fn seen(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Adjustment> {
    sqlx::query_as(&format!(
        "UPDATE goal_adjustments SET seen_at = coalesce(seen_at, now())
         WHERE user_id = $1 AND id = $2 RETURNING {COLUMNS}"
    ))
    .bind(user)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound)
}

/// The latest adjustment: id, goals before and after, answers before, day undone, sport_in_goal
/// before.
type LatestRow = (
    Uuid,
    Json<Macros>,
    Json<Macros>,
    Option<Json<Answers>>,
    Option<NaiveDate>,
    bool,
);

/// Puts back the goals and answers from before the adjustment. Only the latest one, not undone,
/// while the goals are still the ones it set (a change made since is never overwritten).
pub async fn undo(pool: &PgPool, user: Uuid, id: Uuid, today: NaiveDate) -> Result<Goals> {
    let mut tx = pool.begin().await?;
    let cur: Goals = sqlx::query_as(
        "SELECT kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust FROM goals
         WHERE user_id = $1 FOR UPDATE",
    )
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let row: Option<LatestRow> = sqlx::query_as(
        "SELECT id, goals_before, goals_after, answers_before, undone_on, sport_in_goal_before FROM goal_adjustments
             WHERE user_id = $1 ORDER BY at DESC LIMIT 1",
    )
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((latest, before, after, answers, undone, sport_before)) = row else {
        return Err(Error::NotFound);
    };
    if latest != id {
        // Not this user's, or not the latest.
        let exists: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM goal_adjustments WHERE user_id = $1 AND id = $2")
                .bind(user)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        return match exists {
            None => Err(Error::NotFound),
            Some(_) => invalid("Seul le dernier ajustement peut être annulé."),
        };
    }
    if undone.is_some() {
        return invalid("Cet ajustement est déjà annulé.");
    }
    let same = |a: f64, b: f64| (a - b).abs() < 0.05;
    let a = after.0;
    if !(same(cur.kcal, a.kcal)
        && same(cur.protein, a.protein)
        && same(cur.carbs, a.carbs)
        && same(cur.fat, a.fat))
    {
        return invalid(
            "Tes objectifs ont changé depuis cet ajustement : il ne peut plus être annulé.",
        );
    }
    let b = before.0;
    if let Some(Json(answers)) = answers {
        profile::write(
            &mut tx,
            user,
            &answers,
            [b.kcal, b.protein, b.carbs, b.fat],
            sport_before,
        )
        .await?;
        // The goals' weight follows the weigh-ins, not the answers put back.
        sqlx::query("UPDATE goals SET weight_kg = $2 WHERE user_id = $1")
            .bind(user)
            .bind(cur.weight_kg)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(
            "UPDATE goals SET kcal = $2, protein = $3, carbs = $4, fat = $5, sport_in_goal = $6 WHERE user_id = $1",
        )
        .bind(user)
        .bind(b.kcal)
        .bind(b.protein)
        .bind(b.carbs)
        .bind(b.fat)
        .bind(sport_before)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE goal_adjustments SET undone_on = $3, seen_at = coalesce(seen_at, now()) WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .bind(today)
        .execute(&mut *tx)
        .await?;
    let g: Goals = sqlx::query_as(
        "SELECT kcal, protein, carbs, fat, weight_kg, sport_in_goal, auto_adjust FROM goals WHERE user_id = $1",
    )
    .bind(user)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(g)
}
