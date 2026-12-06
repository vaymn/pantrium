//! Ingredients: macros per 100 g, owned by a user.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::model::{check_amount, check_name, Macros};

/// How an ingredient is counted.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type,
)]
#[sqlx(type_name = "ingredient_unit", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    /// By weight: macros per 100 g, quantities in grams.
    #[default]
    G,
    /// By piece (egg, onion, garlic clove): macros per piece, quantities in pieces.
    Piece,
}

impl Unit {
    /// Quantity the macros are given for: 100 g, or 1 piece.
    pub fn per(self) -> f64 {
        match self {
            Unit::G => 100.0,
            Unit::Piece => 1.0,
        }
    }

    /// Largest kcal and grams of each macro allowed for that quantity.
    fn limits(self) -> (f64, f64) {
        match self {
            Unit::G => (900.0, 100.0),
            Unit::Piece => (2000.0, 200.0),
        }
    }

    fn per_label(self) -> &'static str {
        match self {
            Unit::G => "per 100 g",
            Unit::Piece => "per piece",
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Ingredient {
    pub id: Uuid,
    pub name: String,
    pub unit: Unit,
    /// Per 100 g, or per piece when unit = piece.
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    /// Reference food the values were copied from, if any.
    pub food: Option<sqlx::types::Json<FoodRef>>,
    /// Weight of one piece in grams (unit piece made from a food).
    pub piece_grams: Option<f64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoodRef {
    pub id: i32,
    pub name: String,
}

impl Ingredient {
    /// Macros for a quantity in the ingredient's unit.
    pub fn for_quantity(&self, quantity: f64) -> Macros {
        let k = quantity / self.unit.per();
        Macros {
            kcal: self.kcal * k,
            protein: self.protein * k,
            carbs: self.carbs * k,
            fat: self.fat * k,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewIngredient {
    /// e.g. "Riz basmati cru", "Œuf".
    pub name: String,
    /// "g" (default): by weight, macros per 100 g, recipe quantities in grams. "piece": counted
    /// (eggs, onions, garlic cloves), macros per piece, recipe quantities in pieces.
    #[serde(default)]
    pub unit: Unit,
    /// Energy in kcal, per 100 g (unit g) or per piece (unit piece).
    pub kcal: f64,
    /// Protein in grams, per 100 g or per piece.
    pub protein: f64,
    /// Carbohydrates in grams, per 100 g or per piece.
    pub carbs: f64,
    /// Fat in grams, per 100 g or per piece.
    pub fat: f64,
}

/// Partial update: absent = unchanged.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IngredientPatch {
    /// Name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// "g" or "piece". Refused while a recipe uses the ingredient (its quantities would change
    /// meaning); give the macros for the new unit in the same call.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Unit")]
    pub unit: Option<Unit>,
    /// Energy in kcal, per 100 g or per piece (the ingredient's unit).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub kcal: Option<f64>,
    /// Protein in grams, per 100 g or per piece.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub protein: Option<f64>,
    /// Carbohydrates in grams, per 100 g or per piece.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub carbs: Option<f64>,
    /// Fat in grams, per 100 g or per piece.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub fat: Option<f64>,
}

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
    // Serialise creations for this user, so two calls do not both create the same name.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1::text || '/ingredients'))")
        .bind(user)
        .execute(&mut *tx)
        .await?;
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
            return invalid(format!(
                "\"{}\" already exists, counted {has}: use it, or give another name",
                existing.name
            ));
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
    let cur = get(pool, user, id).await?;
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

const COLS: &str = "id, name, unit, kcal, protein, carbs, fat, piece_grams, created_at,
    (SELECT json_build_object('id', f.id, 'name', f.name) FROM foods f
     WHERE f.id = ingredients.food_id) AS food";

/// A macro value for the unit's reference quantity (100 g or one piece).
fn check_macro(field: &str, v: f64, unit: Unit) -> Result<f64> {
    let v = check_amount(field, v)?;
    let (kcal_max, g_max) = unit.limits();
    let max = if field == "kcal" { kcal_max } else { g_max };
    if v > max {
        return invalid(format!("{field} {} cannot exceed {max}", unit.per_label()));
    }
    Ok(v)
}

/// Unique names per user: report the conflict instead of a database error.
fn conflict(e: sqlx::Error) -> Error {
    match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => {
            Error::Validation("an ingredient with this name already exists".into())
        }
        _ => Error::Db(e),
    }
}

pub async fn create(pool: &PgPool, user: Uuid, i: NewIngredient) -> Result<Ingredient> {
    insert(pool, user, i).await
}

/// Name key for matching: lowercase, without accents (French/Latin letters, composed or not),
/// ligatures spelled out, typographic apostrophes and dashes made plain, inner spaces collapsed. "Œufs  frais" and "oeufs frais" match.
pub fn normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.trim().to_lowercase().chars() {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            'ø' => out.push('o'),
            'ß' => out.push_str("ss"),
            // Typographic apostrophes and dashes from web pages.
            '’' | '‘' | 'ʼ' | '`' | '´' => out.push('\''),
            '‐' | '‑' | '‒' | '–' | '—' => out.push('-'),
            // Combining accents (decomposed text): dropped.
            '\u{0300}'..='\u{036f}' => {}
            c if c.is_whitespace() => {
                if !out.ends_with(' ') {
                    out.push(' ')
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// All the user's ingredients, by normalised name.
pub(crate) async fn by_normalized_name(
    db: impl PgExecutor<'_>,
    user: Uuid,
) -> Result<std::collections::HashMap<String, Ingredient>> {
    let q = format!("SELECT {COLS} FROM ingredients WHERE user_id = $1 ORDER BY created_at");
    let all: Vec<Ingredient> = sqlx::query_as(&q).bind(user).fetch_all(db).await?;
    let mut map = std::collections::HashMap::new();
    for i in all {
        map.entry(normalize_name(&i.name)).or_insert(i);
    }
    Ok(map)
}

/// Inserts an ingredient (composable in a transaction).
pub(crate) async fn insert(
    db: impl PgExecutor<'_>,
    user: Uuid,
    i: NewIngredient,
) -> Result<Ingredient> {
    let q = format!(
        "INSERT INTO ingredients (user_id, name, unit, kcal, protein, carbs, fat)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLS}"
    );
    sqlx::query_as(&q)
        .bind(user)
        .bind(check_name(&i.name)?)
        .bind(i.unit)
        .bind(check_macro("kcal", i.kcal, i.unit)?)
        .bind(check_macro("protein", i.protein, i.unit)?)
        .bind(check_macro("carbs", i.carbs, i.unit)?)
        .bind(check_macro("fat", i.fat, i.unit)?)
        .fetch_one(db)
        .await
        .map_err(conflict)
}

pub async fn get(pool: &PgPool, user: Uuid, id: Uuid) -> Result<Ingredient> {
    let q = format!("SELECT {COLS} FROM ingredients WHERE user_id = $1 AND id = $2");
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound)
}

pub async fn list(pool: &PgPool, user: Uuid) -> Result<Vec<Ingredient>> {
    let q = format!("SELECT {COLS} FROM ingredients WHERE user_id = $1 ORDER BY lower(name)");
    Ok(sqlx::query_as(&q).bind(user).fetch_all(pool).await?)
}

/// Values edited by hand, or a new unit, are no longer the reference food's: the link goes.
pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: IngredientPatch) -> Result<Ingredient> {
    update_with(pool, user, id, false, p).await
}

async fn update_with(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    from_food: bool,
    p: IngredientPatch,
) -> Result<Ingredient> {
    let mut tx = pool.begin().await?;
    let q = format!("SELECT {COLS} FROM ingredients WHERE user_id = $1 AND id = $2 FOR UPDATE");
    let cur: Ingredient = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    let unit = p.unit.unwrap_or(cur.unit);
    // Forms send every field: only a changed value counts as an edit.
    let same = |v: Option<f64>, c: f64| v.is_none_or(|v| (v - c).abs() < 1e-9);
    let keep_link = from_food
        || (unit == cur.unit
            && same(p.kcal, cur.kcal)
            && same(p.protein, cur.protein)
            && same(p.carbs, cur.carbs)
            && same(p.fat, cur.fat));
    if unit != cur.unit {
        let used: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM recipe_items WHERE ingredient_id = $1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if used {
            return invalid(
                "this ingredient is used by a recipe: its unit cannot change (create a new ingredient instead)",
            );
        }
    }
    // Values sent are checked; stored ones too when the unit changes (they must fit the new one).
    let pick = |f: &str, v: Option<f64>, d: f64| match v {
        Some(v) => check_macro(f, v, unit),
        None if unit != cur.unit => check_macro(f, d, unit),
        None => Ok(d),
    };
    let q = format!(
        "UPDATE ingredients SET name = $3, unit = $4, kcal = $5, protein = $6, carbs = $7, fat = $8,
           piece_grams = CASE WHEN unit = $4 THEN piece_grams END,
           food_id = CASE WHEN $9 THEN food_id END
         WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let ing = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(unit)
        .bind(pick("kcal", p.kcal, cur.kcal)?)
        .bind(pick("protein", p.protein, cur.protein)?)
        .bind(pick("carbs", p.carbs, cur.carbs)?)
        .bind(pick("fat", p.fat, cur.fat)?)
        .bind(keep_link)
        .fetch_one(&mut *tx)
        .await
        .map_err(conflict)?;
    tx.commit().await?;
    Ok(ing)
}

/// Refused while a recipe uses the ingredient (checked in the DELETE itself: the foreign key
/// cascades so that deleting a user works).
pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    let r = sqlx::query(
        "DELETE FROM ingredients i WHERE i.user_id = $1 AND i.id = $2
         AND NOT EXISTS (SELECT 1 FROM recipe_items ri WHERE ri.ingredient_id = i.id)",
    )
    .bind(user)
    .bind(id)
    .execute(pool)
    .await?;
    if r.rows_affected() == 0 {
        get(pool, user, id).await?; // NotFound if it does not exist
        return invalid("this ingredient is used by a recipe");
    }
    Ok(())
}
