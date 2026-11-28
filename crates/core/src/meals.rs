use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::model::{check_amount, check_name, clean_note, r1, Macros, Slot};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Meal {
    pub id: Uuid,
    pub day: NaiveDate,
    pub slot: Slot,
    pub name: String,
    pub description: String,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub note: Option<String>,
    pub dish_id: Option<Uuid>,
    pub portions: Option<f64>,
    pub created_at: DateTime<Utc>,
}

impl Meal {
    pub fn macros(&self) -> Macros {
        Macros {
            kcal: self.kcal,
            protein: self.protein,
            carbs: self.carbs,
            fat: self.fat,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewMeal {
    /// Day of the meal, YYYY-MM-DD.
    pub day: NaiveDate,
    pub slot: Slot,
    /// Short name, e.g. "Chili con carne".
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    /// Estimation assumption, e.g. "portion estimated at 350 g".
    pub note: Option<String>,
}

/// Partial update: only provided fields change. An empty `note` clears it.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MealPatch {
    pub day: Option<NaiveDate>,
    pub slot: Option<Slot>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub kcal: Option<f64>,
    pub protein: Option<f64>,
    pub carbs: Option<f64>,
    pub fat: Option<f64>,
    pub note: Option<String>,
}

const COLS: &str = "id, day, slot, name, description, kcal, protein, carbs, fat, note, dish_id, portions, created_at";

pub async fn create(pool: &PgPool, user: Uuid, m: NewMeal) -> Result<Meal> {
    let name = check_name(&m.name)?;
    let q = format!(
        "INSERT INTO meals (user_id, day, slot, name, description, kcal, protein, carbs, fat, note)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING {COLS}"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(m.day)
        .bind(m.slot)
        .bind(name)
        .bind(m.description.trim())
        .bind(check_amount("kcal", m.kcal)?.round())
        .bind(r1(check_amount("protein", m.protein)?))
        .bind(r1(check_amount("carbs", m.carbs)?))
        .bind(r1(check_amount("fat", m.fat)?))
        .bind(clean_note(m.note))
        .fetch_one(pool)
        .await?)
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Meal> {
    let q = format!("SELECT {COLS} FROM meals WHERE user_id = $1 AND id = $2");
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound)
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: MealPatch) -> Result<Meal> {
    let cur = get(pool, user, id).await?;
    let opt = |f: &str, v: Option<f64>, d: f64| {
        v.map(|v| check_amount(f, v))
            .transpose()
            .map(|v| v.unwrap_or(d))
    };
    let q = format!(
        "UPDATE meals SET day = $3, slot = $4, name = $5, description = $6, kcal = $7, protein = $8,
         carbs = $9, fat = $10, note = $11 WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(p.day.unwrap_or(cur.day))
        .bind(p.slot.unwrap_or(cur.slot))
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(
            p.description
                .map(|d| d.trim().to_string())
                .unwrap_or(cur.description),
        )
        .bind(opt("kcal", p.kcal, cur.kcal)?.round())
        .bind(r1(opt("protein", p.protein, cur.protein)?))
        .bind(r1(opt("carbs", p.carbs, cur.carbs)?))
        .bind(r1(opt("fat", p.fat, cur.fat)?))
        .bind(match p.note {
            Some(n) => clean_note(Some(n)),
            None => cur.note,
        })
        .fetch_one(pool)
        .await?)
}

pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let r = sqlx::query("DELETE FROM meals WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

pub async fn list_day(pool: &PgPool, user: Uuid, day: NaiveDate) -> Result<Vec<Meal>> {
    let q = format!(
        "SELECT {COLS} FROM meals WHERE user_id = $1 AND day = $2 ORDER BY slot, created_at"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(day)
        .fetch_all(pool)
        .await?)
}
