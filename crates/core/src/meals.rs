use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::db::{fetch_owned, Lock};
use crate::error::{Error, Result};
use crate::model::{
    check_meal_macro, check_name, clean_note, patch, patch_name, patch_note, patch_text, r1,
    Macros, Slot,
};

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
    /// Moment of the day.
    pub slot: Slot,
    /// Short name, e.g. "Chili con carne".
    pub name: String,
    /// What was eaten, free text.
    #[serde(default)]
    pub description: String,
    /// Energy of the meal, in kcal (at most 20 000).
    pub kcal: f64,
    /// Protein, in grams.
    pub protein: f64,
    /// Carbohydrates, in grams.
    pub carbs: f64,
    /// Fat, in grams.
    pub fat: f64,
    /// Estimation assumption, e.g. "portion estimated at 350 g".
    pub note: Option<String>,
}

/// Partial update: only provided fields change. An empty `note` clears it.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MealPatch {
    /// Day, YYYY-MM-DD.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "NaiveDate")]
    pub day: Option<NaiveDate>,
    /// Moment of the day.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Slot")]
    pub slot: Option<Slot>,
    /// Short name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// What was eaten, free text.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub description: Option<String>,
    /// Energy of the meal, in kcal (at most 20 000).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub kcal: Option<f64>,
    /// Protein, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub protein: Option<f64>,
    /// Carbohydrates, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub carbs: Option<f64>,
    /// Fat, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub fat: Option<f64>,
    /// Estimation assumption; an empty string also clears it. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<String>")]
    pub note: Option<Option<String>>,
}

const COLS: &str = "id, day, slot, name, description, kcal, protein, carbs, fat, note, dish_id, portions, created_at";

pub async fn create(pool: &PgPool, user: Uuid, m: NewMeal) -> Result<Meal> {
    insert(pool, user, m, None).await
}

/// Inserts a meal, optionally linked to the dish it was taken from (`(dish_id, portions)`).
/// Takes any executor so dish consumption can run it inside its transaction.
pub(crate) async fn insert(
    exec: impl PgExecutor<'_>,
    user: Uuid,
    m: NewMeal,
    dish: Option<(Uuid, f64)>,
) -> Result<Meal> {
    let name = check_name(&m.name)?;
    let q = format!(
        "INSERT INTO meals (user_id, day, slot, name, description, kcal, protein, carbs, fat, note, dish_id, portions)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING {COLS}"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(m.day)
        .bind(m.slot)
        .bind(name)
        .bind(m.description.trim())
        .bind(check_meal_macro("kcal", m.kcal)?.round())
        .bind(r1(check_meal_macro("protein", m.protein)?))
        .bind(r1(check_meal_macro("carbs", m.carbs)?))
        .bind(r1(check_meal_macro("fat", m.fat)?))
        .bind(clean_note(m.note))
        .bind(dish.map(|d| d.0))
        .bind(dish.map(|d| d.1))
        .fetch_one(exec)
        .await?)
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Meal> {
    fetch_owned(pool, "meals", COLS, user, id, Lock::No).await
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: MealPatch) -> Result<Meal> {
    let mut tx = pool.begin().await?;
    let cur: Meal = fetch_owned(&mut *tx, "meals", COLS, user, id, Lock::ForUpdate).await?;
    let amount = |f: &str, v: Option<f64>, d: f64| patch(v, d, |v| check_meal_macro(f, v));
    let q = format!(
        "UPDATE meals SET day = $3, slot = $4, name = $5, description = $6, kcal = $7, protein = $8,
         carbs = $9, fat = $10, note = $11 WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let meal = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(p.day.unwrap_or(cur.day))
        .bind(p.slot.unwrap_or(cur.slot))
        .bind(patch_name(p.name, cur.name)?)
        .bind(patch_text(p.description, cur.description))
        .bind(amount("kcal", p.kcal, cur.kcal)?.round())
        .bind(r1(amount("protein", p.protein, cur.protein)?))
        .bind(r1(amount("carbs", p.carbs, cur.carbs)?))
        .bind(r1(amount("fat", p.fat, cur.fat)?))
        .bind(patch_note(p.note, cur.note))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(meal)
}

/// Deletes a meal. If it was taken from a batch dish, its portions go back to the stock
/// (capped at the dish's total), in the same transaction.
pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let mut tx = pool.begin().await?;
    // The dish first, then the meal: the order `dishes::eat` and a dish deletion take them in
    // (the other way round could deadlock with the scheduled cleanup).
    sqlx::query(
        "SELECT 1 FROM dishes WHERE user_id = $1
           AND id = (SELECT dish_id FROM meals WHERE user_id = $1 AND id = $2) FOR UPDATE",
    )
    .bind(user)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let row: Option<(Option<Uuid>, Option<f64>)> = sqlx::query_as(
        "DELETE FROM meals WHERE user_id = $1 AND id = $2 RETURNING dish_id, portions",
    )
    .bind(user)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (dish_id, portions) = row.ok_or(Error::NotFound)?;
    if let (Some(dish_id), Some(portions)) = (dish_id, portions) {
        const LEFT: &str = "LEAST(portions, portions_left + $3)";
        sqlx::query(&format!(
            "UPDATE dishes SET portions_left = {LEFT}, emptied_at = {}
             WHERE user_id = $1 AND id = $2 AND kind = 'batch'",
            crate::dishes::emptied_at(LEFT)
        ))
        .bind(user)
        .bind(dish_id)
        .bind(portions)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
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
