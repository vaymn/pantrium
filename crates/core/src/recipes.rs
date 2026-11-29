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
use crate::ingredients::Unit;
use crate::model::{check_amount, check_name, Macros, Slot, NAME_MAX};

#[derive(Debug, Clone, Serialize)]
pub struct RecipeItem {
    pub ingredient_id: Uuid,
    pub ingredient: String,
    /// The ingredient's unit: grams or pieces.
    pub unit: Unit,
    /// In the ingredient's unit.
    pub quantity: f64,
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
    pub steps: Vec<Step>,
    /// Whole recipe.
    pub total: Macros,
    pub per_portion: Macros,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub text: String,
    /// Recipe ingredients used in this step.
    pub items: Vec<StepItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepItem {
    pub ingredient_id: Uuid,
    pub ingredient: String,
    pub unit: Unit,
    /// Partial quantity in the ingredient's unit; null = the recipe's whole quantity of it.
    pub quantity: Option<f64>,
}

/// A step: just its text, or its text with the recipe ingredients it uses.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub enum StepInput {
    Text(String),
    Detailed(StepDetail),
}

// Hand-written instead of `#[serde(untagged)]`, which hides the actual mistake (unknown field,
// bad id) behind "did not match any variant": the agent needs it to fix its call.
impl<'de> Deserialize<'de> for StepInput {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        match serde_json::Value::deserialize(d)? {
            serde_json::Value::String(s) => Ok(StepInput::Text(s)),
            v @ serde_json::Value::Object(_) => StepDetail::deserialize(v)
                .map(StepInput::Detailed)
                .map_err(|e| D::Error::custom(format!("step: {e}"))),
            _ => Err(D::Error::custom(
                "a step is a string or an object { text, items }",
            )),
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepDetail {
    /// The instruction, e.g. "Ajouter les lentilles et couvrir d'eau".
    pub text: String,
    /// Ingredients of this recipe (by ingredient_id) used in this step.
    #[serde(default)]
    pub items: Vec<StepItemInput>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepItemInput {
    /// Must be one of the recipe's ingredients.
    pub ingredient_id: Uuid,
    /// Quantity used in this step, a whole number in the ingredient's unit (grams or pieces), when it is split
    /// over several steps; omit when the
    /// step uses all of it. The partial quantities of an ingredient add up to at most the recipe's.
    pub quantity: Option<f64>,
}

impl From<&str> for StepInput {
    fn from(s: &str) -> Self {
        StepInput::Text(s.to_string())
    }
}
impl From<String> for StepInput {
    fn from(s: String) -> Self {
        StepInput::Text(s)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemInput {
    pub ingredient_id: Uuid,
    /// Quantity in the ingredient's unit, a whole number: grams (unit g) or pieces (unit piece).
    pub quantity: f64,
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
    /// Method as an ordered list of steps, one short instruction each (max 100 steps of 1000
    /// characters). A step is a string, or `{ text, items }` to list the recipe ingredients it uses.
    #[serde(default)]
    pub steps: Vec<StepInput>,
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
    #[schemars(with = "Vec<StepInput>")]
    pub steps: Option<Vec<StepInput>>,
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
    unit: Unit,
    quantity: f64,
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
    position: i32,
    text: String,
}

#[derive(sqlx::FromRow)]
struct StepItemRow {
    recipe_id: Uuid,
    step_position: i32,
    ingredient_id: Uuid,
    ingredient: String,
    unit: Unit,
    quantity: Option<f64>,
}

pub const MAX_STEPS: usize = 100;
pub const MAX_STEP_LEN: usize = 1000;

/// A validated step, ready to store.
struct CheckedStep {
    text: String,
    items: Vec<(Uuid, Option<f64>)>,
}

/// Trims the steps and drops the empty ones; refuses too many or too long steps, and checks the
/// shape of their ingredients (membership in the recipe is checked when writing).
fn check_steps(steps: &[StepInput]) -> Result<Vec<CheckedStep>> {
    let mut out = Vec::new();
    for s in steps {
        let (text, items) = match s {
            StepInput::Text(t) => (t.trim(), &[][..]),
            StepInput::Detailed(d) => (d.text.trim(), &d.items[..]),
        };
        if text.is_empty() {
            continue;
        }
        if text.chars().count() > MAX_STEP_LEN {
            return invalid(format!("a step is at most {MAX_STEP_LEN} characters"));
        }
        let mut checked = Vec::with_capacity(items.len());
        for it in items {
            if checked.iter().any(|(id, _)| *id == it.ingredient_id) {
                return invalid("an ingredient is listed twice in the same step");
            }
            let quantity = match it.quantity {
                Some(q) => Some(check_quantity(q)?),
                None => None,
            };
            checked.push((it.ingredient_id, quantity));
        }
        out.push(CheckedStep {
            text: text.to_string(),
            items: checked,
        });
    }
    if out.len() > MAX_STEPS {
        return invalid(format!("at most {MAX_STEPS} steps"));
    }
    Ok(out)
}

/// Steps of the user's recipes (or of one recipe), by recipe.
async fn load_steps(
    conn: &mut PgConnection,
    user: Uuid,
    recipe: Option<Uuid>,
) -> Result<HashMap<Uuid, Vec<Step>>> {
    let steps: Vec<StepRow> = sqlx::query_as(
        "SELECT s.recipe_id, s.position, s.text FROM recipe_steps s JOIN recipes r ON r.id = s.recipe_id
         WHERE r.user_id = $1 AND ($2::uuid IS NULL OR s.recipe_id = $2) ORDER BY s.recipe_id, s.position",
    )
    .bind(user)
    .bind(recipe)
    .fetch_all(&mut *conn)
    .await?;
    let items: Vec<StepItemRow> = sqlx::query_as(
        "SELECT si.recipe_id, si.step_position, si.ingredient_id, i.name AS ingredient, i.unit, si.quantity
         FROM recipe_step_items si JOIN recipes r ON r.id = si.recipe_id JOIN ingredients i ON i.id = si.ingredient_id
         WHERE r.user_id = $1 AND ($2::uuid IS NULL OR si.recipe_id = $2)
         ORDER BY si.recipe_id, si.step_position, si.position",
    )
    .bind(user)
    .bind(recipe)
    .fetch_all(&mut *conn)
    .await?;
    let mut items_by: HashMap<(Uuid, i32), Vec<StepItem>> = HashMap::new();
    for i in items {
        items_by
            .entry((i.recipe_id, i.step_position))
            .or_default()
            .push(StepItem {
                ingredient_id: i.ingredient_id,
                ingredient: i.ingredient,
                unit: i.unit,
                quantity: i.quantity,
            });
    }
    let mut out: HashMap<Uuid, Vec<Step>> = HashMap::new();
    for s in steps {
        let items = items_by
            .remove(&(s.recipe_id, s.position))
            .unwrap_or_default();
        out.entry(s.recipe_id).or_default().push(Step {
            text: s.text,
            items,
        });
    }
    Ok(out)
}

/// Total quantity of each ingredient in a recipe (in its unit).
async fn ingredient_totals(
    conn: &mut PgConnection,
    recipe: Uuid,
) -> Result<HashMap<Uuid, (f64, Unit)>> {
    let rows: Vec<(Uuid, f64, Unit)> = sqlx::query_as(
        "SELECT ri.ingredient_id, sum(ri.quantity), i.unit FROM recipe_items ri
         JOIN ingredients i ON i.id = ri.ingredient_id
         WHERE ri.recipe_id = $1 GROUP BY ri.ingredient_id, i.unit",
    )
    .bind(recipe)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(id, q, u)| (id, (q, u))).collect())
}

/// After the ingredient list changed: step ingredients no longer in the recipe are removed, and
/// partial quantities of an ingredient that add up to more than its new quantity become "all of it".
async fn prune_step_items(conn: &mut PgConnection, recipe: Uuid) -> Result<()> {
    sqlx::query(
        "DELETE FROM recipe_step_items si WHERE si.recipe_id = $1
         AND NOT EXISTS (SELECT 1 FROM recipe_items ri WHERE ri.recipe_id = $1 AND ri.ingredient_id = si.ingredient_id)",
    )
    .bind(recipe)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE recipe_step_items si SET quantity = NULL WHERE si.recipe_id = $1 AND si.quantity IS NOT NULL
         AND (SELECT sum(o.quantity) FROM recipe_step_items o WHERE o.recipe_id = $1 AND o.ingredient_id = si.ingredient_id)
           > (SELECT sum(ri.quantity) FROM recipe_items ri WHERE ri.recipe_id = $1 AND ri.ingredient_id = si.ingredient_id)",
    )
    .bind(recipe)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn assemble(r: Row, items: Vec<ItemRow>, steps: Vec<Step>) -> Recipe {
    let items: Vec<RecipeItem> = items
        .into_iter()
        .map(|i| {
            let k = i.quantity / i.unit.per();
            RecipeItem {
                ingredient_id: i.ingredient_id,
                ingredient: i.ingredient,
                unit: i.unit,
                quantity: i.quantity,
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

const ITEMS: &str = "SELECT ri.recipe_id, ri.ingredient_id, i.name AS ingredient, i.unit, ri.quantity, i.kcal, i.protein, i.carbs, i.fat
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
    let items = sqlx::query_as(&format!(
        "{ITEMS} AND ri.recipe_id = $2 ORDER BY ri.position"
    ))
    .bind(user)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let steps = load_steps(&mut *conn, user, Some(id))
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok(assemble(row, items, steps))
}

/// Replaces the steps of a recipe (already checked by `check_steps`). Their ingredients must be
/// in the recipe (written first), with partial quantities at most the recipe's.
async fn set_steps(conn: &mut PgConnection, recipe: Uuid, steps: &[CheckedStep]) -> Result<()> {
    sqlx::query("DELETE FROM recipe_steps WHERE recipe_id = $1")
        .bind(recipe)
        .execute(&mut *conn)
        .await?;
    let texts: Vec<&str> = steps.iter().map(|s| s.text.as_str()).collect();
    sqlx::query(
        "INSERT INTO recipe_steps (recipe_id, position, text)
         SELECT $1, (n - 1)::int, t FROM unnest($2::text[]) WITH ORDINALITY AS u(t, n)",
    )
    .bind(recipe)
    .bind(&texts)
    .execute(&mut *conn)
    .await?;
    if steps.iter().all(|s| s.items.is_empty()) {
        return Ok(());
    }
    let totals = ingredient_totals(conn, recipe).await?;
    let mut parts: HashMap<Uuid, f64> = HashMap::new();
    let (mut step_pos, mut pos, mut ids, mut quantities) = (vec![], vec![], vec![], vec![]);
    for (n, s) in steps.iter().enumerate() {
        for (k, (id, g)) in s.items.iter().enumerate() {
            let Some(&(total, unit)) = totals.get(id) else {
                return invalid(format!(
                    "step {}: ingredient {id} is not in the recipe",
                    n + 1
                ));
            };
            if let Some(g) = g {
                let sum = parts.entry(*id).or_default();
                *sum += g;
                if *sum > total + 1e-9 {
                    return invalid(format!(
                        "step {}: the partial quantities of this ingredient add up to more than the recipe's {}",
                        n + 1,
                        fmt_quantity(total, unit)
                    ));
                }
            }
            step_pos.push(n as i32);
            pos.push(k as i32);
            ids.push(*id);
            quantities.push(*g);
        }
    }
    sqlx::query(
        "INSERT INTO recipe_step_items (recipe_id, step_position, position, ingredient_id, quantity)
         SELECT $1, sp, p, i, g FROM unnest($2::int[], $3::int[], $4::uuid[], $5::float8[]) AS u(sp, p, i, g)",
    )
    .bind(recipe)
    .bind(&step_pos)
    .bind(&pos)
    .bind(&ids)
    .bind(&quantities)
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
        let quantity = check_quantity(it.quantity)?;
        let r = sqlx::query(
            "INSERT INTO recipe_items (recipe_id, position, ingredient_id, quantity)
             SELECT $1, $2, id, $4 FROM ingredients WHERE user_id = $3 AND id = $5",
        )
        .bind(recipe)
        .bind(pos as i32)
        .bind(user)
        .bind(quantity)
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
    match &steps {
        Some(steps) => set_steps(&mut tx, id, steps).await?,
        None if p.items.is_some() => prune_step_items(&mut tx, id).await?,
        None => {}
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
        "INSERT INTO recipe_items (recipe_id, position, ingredient_id, quantity)
         SELECT $2, position, ingredient_id, quantity FROM recipe_items WHERE recipe_id = $1",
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
    sqlx::query(
        "INSERT INTO recipe_step_items (recipe_id, step_position, position, ingredient_id, quantity)
         SELECT $2, step_position, position, ingredient_id, quantity FROM recipe_step_items WHERE recipe_id = $1",
    )
    .bind(d.recipe_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let recipe = get_in(&mut tx, user, id).await?;
    tx.commit().await?;
    Ok(recipe)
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

/// A recipe quantity in the ingredient's unit: a whole number of grams or pieces, > 0.
fn check_quantity(q: f64) -> Result<f64> {
    let q = check_amount("quantity", q)?;
    if q <= 0.0 {
        return invalid("quantity must be > 0");
    }
    if q.fract() != 0.0 {
        return invalid("quantity must be a whole number (of grams or pieces)");
    }
    Ok(q)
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
        let k = i.quantity * scale / i.unit.per();
        t + Macros {
            kcal: i.kcal * k,
            protein: i.protein * k,
            carbs: i.carbs * k,
            fat: i.fat * k,
        }
    });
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
