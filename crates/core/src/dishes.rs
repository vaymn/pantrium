//! Dishes: meal prep batches (portions counted down) and recurring dishes (no counter).
//! Macros are stored per portion, unrounded: rounding happens on display and when a meal is logged,
//! so a batch entered as totals adds back up to those totals.
//! Every write that touches `portions_left` runs in a transaction with the dish row locked.

use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::meals::{self, Meal, NewMeal};
use crate::model::{check_amount, check_name, Macros, Slot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type)]
#[sqlx(type_name = "dish_kind", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum DishKind {
    /// Meal prep: a number of portions counted down as they are eaten.
    Batch,
    /// Made often, always available, no counter.
    Recurring,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Dish {
    pub id: Uuid,
    pub kind: DishKind,
    pub name: String,
    pub description: String,
    pub default_slot: Option<Slot>,
    /// Batch only: portions made.
    pub portions: Option<f64>,
    /// Batch only: portions still in stock.
    pub portions_left: Option<f64>,
    /// Per portion.
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    /// Recurring, or batch with portions left.
    pub available: bool,
    /// Recipe it was cooked from, if any.
    pub recipe_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum MacrosFor {
    /// Values are for one portion.
    #[default]
    Portion,
    /// Values are for the whole batch; they get divided by `portions`.
    Total,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewDish {
    pub kind: DishKind,
    /// Short name, e.g. "Soupe de légumes".
    pub name: String,
    /// Ingredients and quantities, free text.
    #[serde(default)]
    pub description: String,
    /// Usual moment of the day, used when eating it without a slot.
    pub default_slot: Option<Slot>,
    /// Batch only (required): number of portions made.
    pub portions: Option<f64>,
    /// Whether kcal/protein/carbs/fat below are for one portion (default) or the whole batch.
    #[serde(default)]
    pub macros_for: MacrosFor,
    /// Energy, in kcal.
    pub kcal: f64,
    /// Protein, in grams.
    pub protein: f64,
    /// Carbohydrates, in grams.
    pub carbs: f64,
    /// Fat, in grams.
    pub fat: f64,
}

/// Partial update: absent = unchanged. Macros are per portion.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DishPatch {
    /// Short name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// Ingredients and quantities, free text.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub description: Option<String>,
    /// Usual moment of the day. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<Slot>")]
    pub default_slot: Option<Option<Slot>>,
    /// Batch only: portions made. Portions left are lowered if above it.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub portions: Option<f64>,
    /// Batch only: portions in stock (manual adjustment), between 0 and `portions`.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub portions_left: Option<f64>,
    /// Energy per portion, in kcal.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub kcal: Option<f64>,
    /// Protein per portion, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub protein: Option<f64>,
    /// Carbohydrates per portion, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub carbs: Option<f64>,
    /// Fat per portion, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub fat: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EatDish {
    pub dish_id: Uuid,
    /// Day of the meal, YYYY-MM-DD.
    pub day: NaiveDate,
    /// Moment of the day; defaults to the dish's usual slot.
    pub slot: Option<Slot>,
    /// Number of portions eaten, in steps of 0.5 (default 1).
    #[serde(default = "one")]
    pub portions: f64,
    /// Free text, e.g. "with extra bread".
    pub note: Option<String>,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Serialize)]
pub struct Eaten {
    pub meal: Meal,
    pub dish: Dish,
}

const COLS: &str = "id, kind, name, description, default_slot, portions, portions_left, kcal, protein, carbs, fat, \
                    created_at, last_used_at, (kind = 'recurring' OR portions_left > 0) AS available, recipe_id";

fn check_portions(field: &str, v: f64) -> Result<f64> {
    let v = check_amount(field, v)?;
    if (v * 2.0).fract() != 0.0 {
        return invalid(format!("{field} must be a multiple of 0.5"));
    }
    Ok(v)
}

pub async fn create(pool: &PgPool, user: Uuid, d: NewDish) -> Result<Dish> {
    insert(pool, user, d, None).await
}

/// Inserts a dish, optionally linked to the recipe it was cooked from. Takes any executor so
/// cooking can run it inside its transaction.
pub(crate) async fn insert(
    exec: impl sqlx::PgExecutor<'_>,
    user: Uuid,
    d: NewDish,
    recipe_id: Option<Uuid>,
) -> Result<Dish> {
    let name = check_name(&d.name)?;
    let portions = match (d.kind, d.portions) {
        (DishKind::Batch, Some(p)) if p > 0.0 => Some(check_portions("portions", p)?),
        (DishKind::Batch, _) => return invalid("a batch dish needs portions > 0"),
        (DishKind::Recurring, None) => None,
        (DishKind::Recurring, Some(_)) => return invalid("a recurring dish has no portions"),
    };
    let div = match (d.macros_for, portions) {
        (MacrosFor::Portion, _) => 1.0,
        (MacrosFor::Total, Some(p)) => p,
        (MacrosFor::Total, None) => return invalid("macros_for = total needs a batch dish"),
    };
    let per = |f: &str, v: f64| check_amount(f, v).map(|v| v / div);
    let q = format!(
        "INSERT INTO dishes (user_id, kind, name, description, default_slot, portions, portions_left, kcal, protein, carbs, fat, recipe_id)
         VALUES ($1, $2, $3, $4, $5, $6, $6, $7, $8, $9, $10, $11) RETURNING {COLS}"
    );
    Ok(sqlx::query_as(&q)
        .bind(user)
        .bind(d.kind)
        .bind(name)
        .bind(d.description.trim())
        .bind(d.default_slot)
        .bind(portions)
        .bind(per("kcal", d.kcal)?)
        .bind(per("protein", d.protein)?)
        .bind(per("carbs", d.carbs)?)
        .bind(per("fat", d.fat)?)
        .bind(recipe_id)
        .fetch_one(exec)
        .await?)
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Dish> {
    let q = format!("SELECT {COLS} FROM dishes WHERE user_id = $1 AND id = $2");
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound)
}

/// Available dishes first, then most recently used (or created).
pub async fn list(pool: &PgPool, user: Uuid) -> Result<Vec<Dish>> {
    let q = format!(
        "SELECT {COLS} FROM dishes WHERE user_id = $1
         ORDER BY available DESC, COALESCE(last_used_at, created_at) DESC"
    );
    Ok(sqlx::query_as(&q).bind(user).fetch_all(pool).await?)
}

/// Locks the dish row for the rest of the transaction.
async fn lock(tx: &mut PgConnection, user: Uuid, id: Uuid) -> Result<Dish> {
    let q = format!("SELECT {COLS} FROM dishes WHERE user_id = $1 AND id = $2 FOR UPDATE");
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(tx)
        .await?
        .ok_or(Error::NotFound)
}

/// Under the row lock, so values not in the patch (notably `portions_left`) are current
/// and a concurrent `eat` cannot be overwritten.
pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: DishPatch) -> Result<Dish> {
    let mut tx = pool.begin().await?;
    let cur = lock(&mut tx, user, id).await?;
    let batch = cur.kind == DishKind::Batch;
    if !batch && (p.portions.is_some() || p.portions_left.is_some()) {
        return invalid("a recurring dish has no portions");
    }
    let portions = match p.portions {
        Some(v) if v > 0.0 => Some(check_portions("portions", v)?),
        Some(_) => return invalid("portions must be > 0"),
        None => cur.portions,
    };
    let left = match p.portions_left {
        Some(v) => {
            let v = check_portions("portions_left", v)?;
            if v > portions.unwrap_or(0.0) {
                return invalid("portions_left cannot exceed portions");
            }
            Some(v)
        }
        // Lowering the total lowers the stock with it.
        None => cur.portions_left.zip(portions).map(|(l, t)| l.min(t)),
    };
    let amount = |f: &str, v: Option<f64>, d: f64| -> Result<f64> {
        Ok(v.map(|v| check_amount(f, v)).transpose()?.unwrap_or(d))
    };
    let q = format!(
        "UPDATE dishes SET name = $3, description = $4, default_slot = $5, portions = $6, portions_left = $7,
         kcal = $8, protein = $9, carbs = $10, fat = $11 WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let dish = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(
            p.description
                .map(|d| d.trim().to_string())
                .unwrap_or(cur.description),
        )
        .bind(p.default_slot.unwrap_or(cur.default_slot))
        .bind(portions)
        .bind(left)
        .bind(amount("kcal", p.kcal, cur.kcal)?)
        .bind(amount("protein", p.protein, cur.protein)?)
        .bind(amount("carbs", p.carbs, cur.carbs)?)
        .bind(amount("fat", p.fat, cur.fat)?)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(dish)
}

/// Adds `delta` portions to a batch's stock (negative to remove), clamped to `0..=portions`.
/// Relative, so a client with a stale view cannot undo portions eaten meanwhile.
pub async fn adjust_stock(pool: &PgPool, user: Uuid, id: Uuid, delta: f64) -> Result<Dish> {
    if !delta.is_finite() || delta == 0.0 || (delta * 2.0).fract() != 0.0 {
        return invalid("delta must be a non-zero multiple of 0.5");
    }
    let mut tx = pool.begin().await?;
    let cur = lock(&mut tx, user, id).await?;
    let (Some(total), Some(left)) = (cur.portions, cur.portions_left) else {
        return invalid("a recurring dish has no portions");
    };
    let q = format!(
        "UPDATE dishes SET portions_left = $3 WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let dish = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind((left + delta).clamp(0.0, total))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(dish)
}

/// Deletes a dish. Meals already taken from it are kept (unlinked).
pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let r = sqlx::query("DELETE FROM dishes WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Logs `portions` of a dish as a meal and, for a batch, takes them out of the stock.
/// One transaction, with the dish row locked so concurrent eats cannot overdraw it.
pub async fn eat(pool: &PgPool, user: Uuid, e: EatDish) -> Result<Eaten> {
    let qty = check_portions("portions", e.portions)?;
    if qty <= 0.0 {
        return invalid("portions must be > 0");
    }
    let mut tx = pool.begin().await?;
    let dish: Dish = lock(&mut tx, user, e.dish_id).await?;
    let Some(slot) = e.slot.or(dish.default_slot) else {
        return invalid("slot is required: this dish has no usual slot");
    };
    let left = match (dish.kind, dish.portions_left) {
        (DishKind::Batch, Some(left)) if left < qty => {
            return invalid(format!("only {left} portion(s) left of {}", dish.name))
        }
        (DishKind::Batch, Some(left)) => Some(left - qty),
        _ => None,
    };
    let per = Macros {
        kcal: dish.kcal,
        protein: dish.protein,
        carbs: dish.carbs,
        fat: dish.fat,
    };
    let meal = meals::insert(
        &mut *tx,
        user,
        NewMeal {
            day: e.day,
            slot,
            name: dish.name.clone(),
            description: String::new(),
            kcal: per.kcal * qty,
            protein: per.protein * qty,
            carbs: per.carbs * qty,
            fat: per.fat * qty,
            note: e.note,
        },
        Some((dish.id, qty)),
    )
    .await?;
    let q = format!("UPDATE dishes SET portions_left = $3, last_used_at = now() WHERE user_id = $1 AND id = $2 RETURNING {COLS}");
    let dish = sqlx::query_as(&q)
        .bind(user)
        .bind(dish.id)
        .bind(left)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Eaten { meal, dish })
}
