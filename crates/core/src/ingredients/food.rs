//! Ingredients made from a reference food (Ciqual): values copied, link kept until edited.

use schemars::JsonSchema;
use serde::Deserialize;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::{
    by_normalized_name, check_macro, conflict, lock_names, normalize_name, update_with, Ingredient,
    IngredientPatch, Unit, COLS,
};
use crate::db::{fetch_owned, Lock};
use crate::error::{invalid, Error, Result};
use crate::model::{check_amount, check_name};

/// An ingredient made from a reference food (Ciqual): its values are copied.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewIngredientFromFood {
    /// Reference food code (from the food search).
    pub food_id: i32,
    /// Name; default: the food's name. An ingredient of the user with the same name (ignoring
    /// case and accents) is returned instead of creating a duplicate.
    #[serde(default)]
    pub name: Option<String>,
    /// "g" (default): macros per 100 g. "piece": give piece_grams.
    #[serde(default)]
    pub unit: Unit,
    /// Weight of one piece in grams (required with unit piece), e.g. 50 for an egg.
    #[serde(default)]
    pub piece_grams: Option<f64>,
}

/// Macros of a food for the unit: per 100 g, or per piece of `piece_grams`.
fn food_macros(
    food: &crate::foods::Food,
    unit: Unit,
    piece_grams: Option<f64>,
) -> Result<([f64; 4], Option<f64>)> {
    let k = match (unit, piece_grams) {
        (Unit::G, None) => 1.0,
        (Unit::G, Some(_)) => return invalid("piece_grams is only for unit piece"),
        (Unit::Piece, None) => {
            return invalid("give piece_grams, the weight of one piece in grams")
        }
        (Unit::Piece, Some(w)) => {
            let w = check_amount("piece_grams", w)?;
            if w <= 0.0 || w > 5000.0 {
                return invalid("piece_grams must be between 0 and 5000");
            }
            w / 100.0
        }
    };
    let m = [
        check_macro("kcal", food.kcal * k, unit)?,
        check_macro("protein", food.protein * k, unit)?,
        check_macro("carbs", food.carbs * k, unit)?,
        check_macro("fat", food.fat * k, unit)?,
    ];
    Ok((m, piece_grams))
}

/// Creates an ingredient from a reference food, or returns the user's ingredient of that name.
pub async fn create_from_food(
    pool: &PgPool,
    user: Uuid,
    i: NewIngredientFromFood,
) -> Result<Ingredient> {
    let mut tx = pool.begin().await?;
    lock_names(&mut tx, user).await?;
    let name = match &i.name {
        Some(n) => check_name(n)?,
        None => food_or_invalid(&mut *tx, i.food_id).await?.name,
    };
    if let Some(existing) = by_normalized_name(&mut *tx, user)
        .await?
        .remove(&normalize_name(&name))
    {
        // Reused only when counted the same way: 2 eggs must not become 2 g of egg.
        if existing.unit != i.unit {
            let has = match existing.unit {
                Unit::G => "by weight",
                Unit::Piece => "by piece",
            };
            return Err(Error::Conflict(format!(
                "\"{}\" already exists, counted {has}: use it, or give another name",
                existing.name
            )));
        }
        return Ok(existing);
    }
    let ing = insert_from_food(&mut tx, user, &name, &i).await?;
    tx.commit().await?;
    Ok(ing)
}

async fn food_or_invalid(db: impl PgExecutor<'_>, id: i32) -> Result<crate::foods::Food> {
    match crate::foods::get(db, id).await {
        Err(Error::NotFound) => invalid(format!("unknown food {id} (see the food search)")),
        r => r,
    }
}

/// Inserts an ingredient made from a food (composable in a transaction); `name` is already checked.
pub(crate) async fn insert_from_food(
    db: &mut sqlx::PgConnection,
    user: Uuid,
    name: &str,
    i: &NewIngredientFromFood,
) -> Result<Ingredient> {
    let food = food_or_invalid(&mut *db, i.food_id).await?;
    let (m, piece_grams) = food_macros(&food, i.unit, i.piece_grams)?;
    let q = format!(
        "INSERT INTO ingredients (user_id, name, unit, kcal, protein, carbs, fat, food_id, piece_grams)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {COLS}"
    );
    sqlx::query_as(&q)
        .bind(user)
        .bind(name)
        .bind(i.unit)
        .bind(m[0])
        .bind(m[1])
        .bind(m[2])
        .bind(m[3])
        .bind(food.id)
        .bind(piece_grams)
        .fetch_one(db)
        .await
        .map_err(conflict)
}

/// Copies the values of the ingredient's reference food again (for its unit and piece weight).
pub async fn refresh_from_food(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Ingredient> {
    let cur: Ingredient = fetch_owned(pool, "ingredients", COLS, user, id, Lock::No).await?;
    let Some(food) = &cur.food else {
        return invalid("this ingredient was not made from a reference food");
    };
    let food = crate::foods::get(pool, food.id).await?;
    let (m, _) = food_macros(&food, cur.unit, cur.piece_grams)?;
    update_with(
        pool,
        user,
        id,
        true,
        IngredientPatch {
            kcal: Some(m[0]),
            protein: Some(m[1]),
            carbs: Some(m[2]),
            fat: Some(m[3]),
            ..Default::default()
        },
    )
    .await
}
