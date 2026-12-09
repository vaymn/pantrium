use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::{delete_owned, fetch_owned, Lock};
use crate::error::Result;
use crate::model::{check_max, check_name, clean_note};

fn check_minutes(m: f64) -> Result<f64> {
    check_max("minutes", m, 1440.0, "min")
}

fn check_kcal(k: f64) -> Result<f64> {
    Ok(check_max("kcal", k, 10_000.0, "kcal")?.round())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Activity {
    pub id: Uuid,
    pub day: NaiveDate,
    pub name: String,
    pub minutes: Option<f64>,
    pub kcal: f64,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewActivity {
    /// Day of the activity, YYYY-MM-DD.
    pub day: NaiveDate,
    /// e.g. "Vélo", "Marche 12 000 pas".
    pub name: String,
    /// Duration, in minutes (at most 1 440).
    pub minutes: Option<f64>,
    /// Extra energy burned on top of a normal day, in kcal (lower end of the range, at most 10 000).
    pub kcal: f64,
    /// Estimation assumption.
    pub note: Option<String>,
}

/// Partial update: only provided fields change. An empty `note` clears it.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActivityPatch {
    /// Day, YYYY-MM-DD.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "NaiveDate")]
    pub day: Option<NaiveDate>,
    /// Activity name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// Duration, in minutes (at most 1 440). `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<f64>")]
    pub minutes: Option<Option<f64>>,
    /// Extra energy burned on top of a normal day, in kcal (lower end of the range, at most 10 000).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub kcal: Option<f64>,
    /// Estimation assumption; an empty string also clears it. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<String>")]
    pub note: Option<Option<String>>,
}

const COLS: &str = "id, day, name, minutes, kcal, note, created_at";

pub async fn create(pool: &PgPool, user: Uuid, a: NewActivity) -> Result<Activity> {
    let q = format!(
        "INSERT INTO activities (user_id, day, name, minutes, kcal, note)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {COLS}"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(a.day)
        .bind(check_name(&a.name)?)
        .bind(a.minutes.map(check_minutes).transpose()?)
        .bind(check_kcal(a.kcal)?)
        .bind(clean_note(a.note))
        .fetch_one(pool)
        .await?)
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Activity> {
    fetch_owned(pool, "activities", COLS, user, id, Lock::No).await
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: ActivityPatch) -> Result<Activity> {
    let mut tx = pool.begin().await?;
    let cur: Activity =
        fetch_owned(&mut *tx, "activities", COLS, user, id, Lock::ForUpdate).await?;
    let q = format!(
        "UPDATE activities SET day = $3, name = $4, minutes = $5, kcal = $6, note = $7
         WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let a = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(p.day.unwrap_or(cur.day))
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(match p.minutes {
            Some(Some(m)) => Some(check_minutes(m)?),
            Some(None) => None,
            None => cur.minutes,
        })
        .bind(match p.kcal {
            Some(k) => check_kcal(k)?,
            None => cur.kcal,
        })
        .bind(match p.note {
            Some(n) => clean_note(n),
            None => cur.note,
        })
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(a)
}

pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    delete_owned(pool, "activities", user, id).await
}

pub async fn list_day(pool: &PgPool, user: Uuid, day: NaiveDate) -> Result<Vec<Activity>> {
    let q = format!(
        "SELECT {COLS} FROM activities WHERE user_id = $1 AND day = $2 ORDER BY created_at"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(day)
        .fetch_all(pool)
        .await?)
}
