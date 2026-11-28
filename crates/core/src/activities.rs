use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::model::{check_amount, check_name, clean_note};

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
    /// Duration, in minutes.
    pub minutes: Option<f64>,
    /// Extra energy burned on top of a normal day, in kcal (lower end of the range).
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
    /// Duration, in minutes. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<f64>")]
    pub minutes: Option<Option<f64>>,
    /// Extra energy burned on top of a normal day, in kcal (lower end of the range).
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
        .bind(a.minutes.map(|m| check_amount("minutes", m)).transpose()?)
        .bind(check_amount("kcal", a.kcal)?.round())
        .bind(clean_note(a.note))
        .fetch_one(pool)
        .await?)
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Activity> {
    let q = format!("SELECT {COLS} FROM activities WHERE user_id = $1 AND id = $2");
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound)
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: ActivityPatch) -> Result<Activity> {
    let cur = get(pool, user, id).await?;
    let q = format!(
        "UPDATE activities SET day = $3, name = $4, minutes = $5, kcal = $6, note = $7
         WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(p.day.unwrap_or(cur.day))
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(match p.minutes {
            Some(Some(m)) => Some(check_amount("minutes", m)?),
            Some(None) => None,
            None => cur.minutes,
        })
        .bind(match p.kcal {
            Some(k) => check_amount("kcal", k)?.round(),
            None => cur.kcal,
        })
        .bind(match p.note {
            Some(n) => clean_note(n),
            None => cur.note,
        })
        .fetch_one(pool)
        .await?)
}

pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let r = sqlx::query("DELETE FROM activities WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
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
