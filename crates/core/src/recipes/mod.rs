//! Recipes: lines (each with its own copy of a food's values) and quantities; macros are
//! computed from the lines. Cooking a recipe creates a batch dish with the recipe's totals.

mod cook;
mod copy;
pub mod import;
mod lines;
mod model;
mod steps;

pub use cook::{cook, default_portions};
pub use copy::duplicate;
pub use lines::refresh_item;
pub use model::*;
pub use steps::{MAX_STEPS, MAX_STEP_LEN};

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::foods::Unit;
use crate::model::{check_max, check_name, patch, patch_name, patch_text, Macros, Slot};
use lines::{load_items, set_items, ItemRow, ITEMS};
use steps::{check_steps, load_steps, prune_step_items, set_steps};

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    name: String,
    description: String,
    portions: f64,
    default_slot: Option<Slot>,
    created_at: DateTime<Utc>,
}

fn check_portions(v: f64) -> Result<f64> {
    let v = check_max("portions", v, 1000.0, "portions")?;
    if v <= 0.0 || (v * 2.0).fract() != 0.0 {
        return invalid("portions must be a positive multiple of 0.5");
    }
    Ok(v)
}

fn assemble(r: Row, items: Vec<ItemRow>, steps: Vec<Step>) -> Recipe {
    let items: Vec<RecipeItem> = items.into_iter().map(ItemRow::into_item).collect();
    let total = items.iter().fold(Macros::default(), |t, i| t + i.macros);
    let per = Macros {
        kcal: total.kcal / r.portions,
        protein: total.protein / r.portions,
        carbs: total.carbs / r.portions,
        fat: total.fat / r.portions,
    };
    Recipe {
        id: r.id,
        name: r.name,
        description: r.description,
        portions: r.portions,
        default_slot: r.default_slot,
        steps,
        items: items
            .into_iter()
            .map(|i| RecipeItem {
                macros: i.macros.rounded(),
                ..i
            })
            .collect(),
        total: total.rounded(),
        per_portion: per.rounded(),
        created_at: r.created_at,
    }
}

pub async fn list(pool: &PgPool, user: Uuid) -> Result<Vec<Recipe>> {
    let rows: Vec<Row> =
        sqlx::query_as("SELECT id, name, description, portions, default_slot, created_at FROM recipes WHERE user_id = $1 ORDER BY lower(name)")
            .bind(user)
            .fetch_all(pool)
            .await?;
    let items: Vec<ItemRow> =
        sqlx::query_as(&format!("{ITEMS} ORDER BY ri.recipe_id, ri.position"))
            .bind(user)
            .fetch_all(pool)
            .await?;
    let mut steps_by = load_steps(&mut *pool.acquire().await?, user, None).await?;
    let mut by_recipe: HashMap<Uuid, Vec<ItemRow>> = HashMap::new();
    for i in items {
        by_recipe.entry(i.recipe_id).or_default().push(i);
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            let items = by_recipe.remove(&r.id).unwrap_or_default();
            let steps = steps_by.remove(&r.id).unwrap_or_default();
            assemble(r, items, steps)
        })
        .collect())
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Recipe> {
    get_in(&mut *pool.acquire().await?, user, id).await
}

async fn get_in(conn: &mut PgConnection, user: Uuid, id: Uuid) -> Result<Recipe> {
    let row: Row = sqlx::query_as("SELECT id, name, description, portions, default_slot, created_at FROM recipes WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NotFound)?;
    let items = load_items(&mut *conn, user, id).await?;
    let steps = load_steps(&mut *conn, user, Some(id))
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok(assemble(row, items, steps))
}

pub async fn create(pool: &PgPool, user: Uuid, r: NewRecipe) -> Result<Recipe> {
    let mut tx = pool.begin().await?;
    let recipe = create_in(&mut tx, user, r).await?;
    tx.commit().await?;
    Ok(recipe)
}

/// Creates a recipe inside the caller's transaction.
pub(crate) async fn create_in(tx: &mut PgConnection, user: Uuid, r: NewRecipe) -> Result<Recipe> {
    let steps = check_steps(&r.steps)?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO recipes (user_id, name, description, portions, default_slot) VALUES ($1, $2, $3, $4, $5) RETURNING id")
        .bind(user)
        .bind(check_name(&r.name)?)
        .bind(r.description.trim())
        .bind(check_portions(r.portions)?)
        .bind(r.default_slot)
        .fetch_one(&mut *tx)
        .await?;
    set_items(tx, user, id, &r.items).await?;
    set_steps(tx, id, &steps).await?;
    get_in(tx, user, id).await
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: RecipePatch) -> Result<Recipe> {
    let steps = p.steps.as_deref().map(check_steps).transpose()?;
    let mut tx = pool.begin().await?;
    lock(&mut tx, user, id).await?;
    let cur = get_in(&mut tx, user, id).await?;
    sqlx::query("UPDATE recipes SET name = $3, description = $4, portions = $5, default_slot = $6 WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .bind(patch_name(p.name, cur.name)?)
        .bind(patch_text(p.description, cur.description))
        .bind(patch(p.portions, cur.portions, check_portions)?)
        .bind(p.default_slot.unwrap_or(cur.default_slot))
        .execute(&mut *tx)
        .await?;
    if let Some(items) = &p.items {
        set_items(&mut tx, user, id, items).await?;
    }
    match &steps {
        Some(steps) => set_steps(&mut tx, id, steps).await?,
        None if p.items.is_some() => prune_step_items(&mut tx, id).await?,
        None => {}
    }
    let recipe = get_in(&mut tx, user, id).await?;
    tx.commit().await?;
    Ok(recipe)
}

/// Concurrent writes to the same recipe run one after the other (lines are rewritten).
async fn lock(conn: &mut PgConnection, user: Uuid, id: Uuid) -> Result<()> {
    sqlx::query("SELECT 1 FROM recipes WHERE user_id = $1 AND id = $2 FOR UPDATE")
        .bind(user)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(())
}

/// Deletes a recipe. Dishes already cooked from it are kept (unlinked).
pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    crate::db::delete_owned(pool, "recipes", user, id).await
}

/// A quantity for the dish description, in French: "1,5 kg", "150 g", "2 pièces".
fn fmt_quantity(q: f64, unit: Unit) -> String {
    fmt_quantity_en(q, unit).replace('.', ",")
}

fn fmt_quantity_en(q: f64, unit: Unit) -> String {
    match unit {
        Unit::G if q >= 1000.0 && (q % 100.0) == 0.0 => format!("{} kg", q / 1000.0),
        Unit::G => format!("{} g", (q * 10.0).round() / 10.0),
        Unit::Piece => {
            // To the half from half a piece; below, to the tenth (at least 0.1).
            let n = if q >= 0.5 {
                (q * 2.0).round() / 2.0
            } else {
                ((q * 10.0).round() / 10.0).max(0.1)
            };
            format!("{n} pièce{}", if n > 1.0 { "s" } else { "" })
        }
    }
}

/// A recipe quantity in the line's unit: a whole number of grams or pieces, > 0.
fn check_quantity(q: f64) -> Result<f64> {
    let q = check_max("quantity", q, 100_000.0, "(g or pieces)")?;
    if q <= 0.0 {
        return invalid("quantity must be > 0");
    }
    if q.fract() != 0.0 {
        return invalid("quantity must be a whole number (of grams or pieces)");
    }
    Ok(q)
}
