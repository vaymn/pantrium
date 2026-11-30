//! Cooking a recipe into a batch dish.

use sqlx::PgPool;

use super::{check_portions, fmt_quantity, CookRecipe, ItemRow, Row, ITEMS};
use crate::dishes::{self, Dish, DishKind, MacrosFor, NewDish};
use crate::error::{invalid, Error, Result};
use crate::model::{check_amount, Macros};
use uuid::Uuid;

/// Default portions for a scaled recipe, rounded to the nearest half portion (min 0.5).
pub fn default_portions(recipe_portions: f64, scale: f64) -> f64 {
    ((recipe_portions * scale * 2.0).round() / 2.0).max(0.5)
}

/// Creates a batch dish from a recipe: totals × scale, divided into the portions made.
/// One transaction: the recipe row is locked (it cannot be deleted meanwhile), quantities and
/// ingredient macros are read together, and the dish is inserted already linked to the recipe.
pub async fn cook(pool: &PgPool, user: Uuid, c: CookRecipe) -> Result<Dish> {
    let scale = check_amount("scale", c.scale)?;
    if scale <= 0.0 {
        return invalid("scale must be > 0");
    }
    let mut tx = pool.begin().await?;
    let row: Row = sqlx::query_as(
        "SELECT id, name, description, portions, default_slot, created_at FROM recipes WHERE user_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(user)
    .bind(c.recipe_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let items: Vec<ItemRow> = sqlx::query_as(&format!(
        "{ITEMS} AND ri.recipe_id = $2 ORDER BY ri.position"
    ))
    .bind(user)
    .bind(row.id)
    .fetch_all(&mut *tx)
    .await?;
    if items.is_empty() {
        return invalid("this recipe has no ingredients");
    }
    let portions = check_portions(
        c.portions
            .unwrap_or_else(|| default_portions(row.portions, scale)),
    )?;
    // Unrounded totals, so the dish adds back up exactly.
    let total = items
        .iter()
        .fold(Macros::default(), |t, i| t + i.macros(scale));
    let description = items
        .iter()
        .map(|i| {
            format!(
                "{} {}",
                fmt_quantity(i.quantity * scale, i.unit),
                i.ingredient
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let dish = dishes::insert(
        &mut *tx,
        user,
        NewDish {
            kind: DishKind::Batch,
            name: row.name,
            description,
            default_slot: row.default_slot,
            portions: Some(portions),
            macros_for: MacrosFor::Total,
            kcal: total.kcal,
            protein: total.protein,
            carbs: total.carbs,
            fat: total.fat,
        },
        Some(row.id),
    )
    .await?;
    tx.commit().await?;
    Ok(dish)
}
