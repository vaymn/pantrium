//! Recipes: ingredients with quantities; macros are computed from the ingredients.
//! Cooking a recipe creates a batch dish with the recipe's totals.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::dishes::{self, Dish, DishKind, MacrosFor, NewDish};
use crate::error::{invalid, Error, Result};
use crate::model::{check_amount, check_name, Macros, Slot, NAME_MAX};

#[derive(Debug, Clone, Serialize)]
pub struct RecipeItem {
    pub ingredient_id: Uuid,
    pub ingredient: String,
    pub grams: f64,
    /// For this quantity.
    pub macros: Macros,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recipe {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    /// Portions the recipe makes.
    pub portions: f64,
    pub default_slot: Option<Slot>,
    pub items: Vec<RecipeItem>,
    /// Ordered steps.
    pub steps: Vec<String>,
    /// Whole recipe.
    pub total: Macros,
    pub per_portion: Macros,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemInput {
    pub ingredient_id: Uuid,
    /// Quantity in grams (for pieces, multiply by the ingredient's piece_g).
    pub grams: f64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRecipe {
    /// e.g. "Chili con carne".
    pub name: String,
    /// Remarks, free text (tips, storage, variants); the method goes in `steps`.
    #[serde(default)]
    pub description: String,
    /// Number of portions the recipe makes, in steps of 0.5.
    pub portions: f64,
    /// Usual moment of the day, given to the dishes cooked from it.
    pub default_slot: Option<Slot>,
    /// Ingredients and quantities, in order.
    pub items: Vec<ItemInput>,
    /// Method as an ordered list of steps, one short instruction each (max 100 steps of 1000 characters).
    #[serde(default)]
    pub steps: Vec<String>,
}

/// Partial update: absent = unchanged. `items` replaces the whole list.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecipePatch {
    /// Name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// Remarks, free text (tips, storage, variants). An empty string clears them.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub description: Option<String>,
    /// Number of portions the recipe makes, in steps of 0.5.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub portions: Option<f64>,
    /// Usual moment of the day. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<Slot>")]
    pub default_slot: Option<Option<Slot>>,
    /// The full new list of ingredients and quantities.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Vec<ItemInput>")]
    pub items: Option<Vec<ItemInput>>,
    /// The full new ordered list of steps (replaces the current one).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Vec<String>")]
    pub steps: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CookRecipe {
    pub recipe_id: Uuid,
    /// Multiplies every quantity (2 = double batch). Default 1.
    #[serde(default = "one")]
    pub scale: f64,
    /// Portions actually made; defaults to the recipe's portions × scale.
    pub portions: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DuplicateRecipe {
    pub recipe_id: Uuid,
    /// Name of the copy; default "<name> (copie)", numbered if already taken.
    pub name: Option<String>,
}

fn one() -> f64 {
    1.0
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    name: String,
    description: String,
    portions: f64,
    default_slot: Option<Slot>,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ItemRow {
    recipe_id: Uuid,
    ingredient_id: Uuid,
    ingredient: String,
    grams: f64,
    kcal: f64,
    protein: f64,
    carbs: f64,
    fat: f64,
}

fn check_portions(v: f64) -> Result<f64> {
    let v = check_amount("portions", v)?;
    if v <= 0.0 || (v * 2.0).fract() != 0.0 {
        return invalid("portions must be a positive multiple of 0.5");
    }
    Ok(v)
}

#[derive(sqlx::FromRow)]
struct StepRow {
    recipe_id: Uuid,
    text: String,
}

pub const MAX_STEPS: usize = 100;
pub const MAX_STEP_LEN: usize = 1000;

/// Trims the steps and drops the empty ones; refuses too many or too long steps.
fn check_steps(steps: &[String]) -> Result<Vec<String>> {
    let steps: Vec<String> = steps
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if steps.len() > MAX_STEPS {
        return invalid(format!("at most {MAX_STEPS} steps"));
    }
    if steps.iter().any(|s| s.chars().count() > MAX_STEP_LEN) {
        return invalid(format!("a step is at most {MAX_STEP_LEN} characters"));
    }
    Ok(steps)
}

fn assemble(r: Row, items: Vec<ItemRow>, steps: Vec<String>) -> Recipe {
    let items: Vec<RecipeItem> = items
        .into_iter()
        .map(|i| {
            let k = i.grams / 100.0;
            RecipeItem {
                ingredient_id: i.ingredient_id,
                ingredient: i.ingredient,
                grams: i.grams,
                macros: Macros {
                    kcal: i.kcal * k,
                    protein: i.protein * k,
                    carbs: i.carbs * k,
                    fat: i.fat * k,
                },
            }
        })
        .collect();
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

const ITEMS: &str = "SELECT ri.recipe_id, ri.ingredient_id, i.name AS ingredient, ri.grams, i.kcal, i.protein, i.carbs, i.fat
     FROM recipe_items ri JOIN recipes r ON r.id = ri.recipe_id JOIN ingredients i ON i.id = ri.ingredient_id
     WHERE r.user_id = $1";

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
    let steps: Vec<StepRow> = sqlx::query_as(
        "SELECT s.recipe_id, s.text FROM recipe_steps s JOIN recipes r ON r.id = s.recipe_id
         WHERE r.user_id = $1 ORDER BY s.recipe_id, s.position",
    )
    .bind(user)
    .fetch_all(pool)
    .await?;
    let mut by_recipe: HashMap<Uuid, Vec<ItemRow>> = HashMap::new();
    for i in items {
        by_recipe.entry(i.recipe_id).or_default().push(i);
    }
    let mut steps_by: HashMap<Uuid, Vec<String>> = HashMap::new();
    for s in steps {
        steps_by.entry(s.recipe_id).or_default().push(s.text);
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
    let items = sqlx::query_as(&format!(
        "{ITEMS} AND ri.recipe_id = $2 ORDER BY ri.position"
    ))
    .bind(user)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let steps =
        sqlx::query_scalar("SELECT text FROM recipe_steps WHERE recipe_id = $1 ORDER BY position")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(assemble(row, items, steps))
}

/// Replaces the steps of a recipe (already checked by `check_steps`).
async fn set_steps(conn: &mut PgConnection, recipe: Uuid, steps: &[String]) -> Result<()> {
    sqlx::query("DELETE FROM recipe_steps WHERE recipe_id = $1")
        .bind(recipe)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO recipe_steps (recipe_id, position, text)
         SELECT $1, (n - 1)::int, t FROM unnest($2::text[]) WITH ORDINALITY AS u(t, n)",
    )
    .bind(recipe)
    .bind(steps)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Replaces the items of a recipe. Each ingredient must belong to the user.
async fn set_items(
    conn: &mut PgConnection,
    user: Uuid,
    recipe: Uuid,
    items: &[ItemInput],
) -> Result<()> {
    sqlx::query("DELETE FROM recipe_items WHERE recipe_id = $1")
        .bind(recipe)
        .execute(&mut *conn)
        .await?;
    for (pos, it) in items.iter().enumerate() {
        let grams = check_amount("grams", it.grams)?;
        if grams <= 0.0 {
            return invalid("grams must be > 0");
        }
        let r = sqlx::query(
            "INSERT INTO recipe_items (recipe_id, position, ingredient_id, grams)
             SELECT $1, $2, id, $4 FROM ingredients WHERE user_id = $3 AND id = $5",
        )
        .bind(recipe)
        .bind(pos as i32)
        .bind(user)
        .bind(grams)
        .bind(it.ingredient_id)
        .execute(&mut *conn)
        .await?;
        if r.rows_affected() == 0 {
            return invalid(format!("unknown ingredient {}", it.ingredient_id));
        }
    }
    Ok(())
}

pub async fn create(pool: &PgPool, user: Uuid, r: NewRecipe) -> Result<Recipe> {
    let steps = check_steps(&r.steps)?;
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO recipes (user_id, name, description, portions, default_slot) VALUES ($1, $2, $3, $4, $5) RETURNING id")
        .bind(user)
        .bind(check_name(&r.name)?)
        .bind(r.description.trim())
        .bind(check_portions(r.portions)?)
        .bind(r.default_slot)
        .fetch_one(&mut *tx)
        .await?;
    set_items(&mut tx, user, id, &r.items).await?;
    set_steps(&mut tx, id, &steps).await?;
    let recipe = get_in(&mut tx, user, id).await?;
    tx.commit().await?;
    Ok(recipe)
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: RecipePatch) -> Result<Recipe> {
    let steps = p.steps.as_deref().map(check_steps).transpose()?;
    let mut tx = pool.begin().await?;
    let cur = get_in(&mut tx, user, id).await?;
    sqlx::query("UPDATE recipes SET name = $3, description = $4, portions = $5, default_slot = $6 WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(p.description.map(|d| d.trim().to_string()).unwrap_or(cur.description))
        .bind(match p.portions {
            Some(v) => check_portions(v)?,
            None => cur.portions,
        })
        .bind(p.default_slot.unwrap_or(cur.default_slot))
        .execute(&mut *tx)
        .await?;
    if let Some(items) = &p.items {
        set_items(&mut tx, user, id, items).await?;
    }
    if let Some(steps) = &steps {
        set_steps(&mut tx, id, steps).await?;
    }
    let recipe = get_in(&mut tx, user, id).await?;
    tx.commit().await?;
    Ok(recipe)
}

/// Deletes a recipe. Dishes already cooked from it are kept (unlinked).
pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let r = sqlx::query("DELETE FROM recipes WHERE user_id = $1 AND id = $2")
        .bind(user)
        .bind(id)
        .execute(pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// "<base> (copie)", then "(copie 2)", "(copie 3)"… : the first one not in `taken` (lowercase).
/// A previous copy suffix is dropped from the base, and the base is shortened to fit NAME_MAX.
fn copy_name(name: &str, taken: &std::collections::HashSet<String>) -> String {
    let mut base = name.trim();
    if let Some(i) = base.rfind(" (copie") {
        let rest = &base[i + " (copie".len()..];
        let num = rest.strip_suffix(')').map(|n| n.trim());
        if num.is_some_and(|n| n.is_empty() || n.chars().all(|c| c.is_ascii_digit())) && i > 0 {
            base = &base[..i];
        }
    }
    (1..)
        .map(|n| {
            let suffix = if n == 1 {
                " (copie)".to_string()
            } else {
                format!(" (copie {n})")
            };
            let keep = NAME_MAX.saturating_sub(suffix.chars().count());
            let b: String = base.chars().take(keep).collect();
            format!("{}{suffix}", b.trim_end())
        })
        .find(|c| !taken.contains(&c.to_lowercase()))
        .expect("an unused copy number exists")
}

/// Copies a recipe with its ingredients, steps and remarks, in one transaction.
pub async fn duplicate(pool: &PgPool, user: Uuid, d: DuplicateRecipe) -> Result<Recipe> {
    let given = d.name.as_deref().map(check_name).transpose()?;
    let mut tx = pool.begin().await?;
    // Serialises copies per user, so two at once cannot pick the same free name.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('recipes.duplicate'), hashtext($1::text))")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let src: String =
        sqlx::query_scalar("SELECT name FROM recipes WHERE user_id = $1 AND id = $2 FOR SHARE")
            .bind(user)
            .bind(d.recipe_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::NotFound)?;
    let taken: std::collections::HashSet<String> =
        sqlx::query_scalar::<_, String>("SELECT lower(name) FROM recipes WHERE user_id = $1")
            .bind(user)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let name = match given {
        Some(n) if taken.contains(&n.to_lowercase()) => {
            return invalid(format!("a recipe is already named \"{n}\""))
        }
        Some(n) => n,
        None => copy_name(&src, &taken),
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO recipes (user_id, name, description, portions, default_slot)
         SELECT user_id, $3, description, portions, default_slot FROM recipes WHERE user_id = $1 AND id = $2
         RETURNING id",
    )
    .bind(user)
    .bind(d.recipe_id)
    .bind(&name)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO recipe_items (recipe_id, position, ingredient_id, grams)
         SELECT $2, position, ingredient_id, grams FROM recipe_items WHERE recipe_id = $1",
    )
    .bind(d.recipe_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO recipe_steps (recipe_id, position, text)
         SELECT $2, position, text FROM recipe_steps WHERE recipe_id = $1",
    )
    .bind(d.recipe_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let recipe = get_in(&mut tx, user, id).await?;
    tx.commit().await?;
    Ok(recipe)
}

fn fmt_grams(g: f64) -> String {
    if g >= 1000.0 && (g % 100.0) == 0.0 {
        format!("{} kg", g / 1000.0)
    } else {
        format!("{} g", (g * 10.0).round() / 10.0)
    }
}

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
    let total = items.iter().fold(Macros::default(), |t, i| {
        let k = i.grams * scale / 100.0;
        t + Macros {
            kcal: i.kcal * k,
            protein: i.protein * k,
            carbs: i.carbs * k,
            fat: i.fat * k,
        }
    });
    let description = items
        .iter()
        .map(|i| format!("{} {}", fmt_grams(i.grams * scale), i.ingredient))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn taken(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_lowercase()).collect()
    }

    #[test]
    fn copy_names() {
        assert_eq!(copy_name("Chili", &taken(&["Chili"])), "Chili (copie)");
        assert_eq!(
            copy_name("Chili", &taken(&["Chili", "chili (COPIE)"])),
            "Chili (copie 2)"
        );
        // Copying a copy numbers it instead of stacking suffixes.
        assert_eq!(
            copy_name("Chili (copie)", &taken(&["Chili", "Chili (copie)"])),
            "Chili (copie 2)"
        );
        assert_eq!(
            copy_name(
                "Chili (copie 2)",
                &taken(&["Chili (copie)", "Chili (copie 2)"])
            ),
            "Chili (copie 3)"
        );
        // Not a copy suffix: kept.
        assert_eq!(
            copy_name("Pâte (copieuse)", &taken(&[])),
            "Pâte (copieuse) (copie)"
        );
        // Long names are shortened to fit.
        let long = "x".repeat(NAME_MAX);
        let c = copy_name(&long, &taken(&[]));
        assert_eq!(c.chars().count(), NAME_MAX);
        assert!(c.ends_with(" (copie)"));
    }
}
