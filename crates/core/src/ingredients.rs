//! Ingredients: macros per 100 g, owned by a user.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::error::{invalid, Error, Result};
use crate::model::{check_amount, check_name, Macros};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Ingredient {
    pub id: Uuid,
    pub name: String,
    /// Per 100 g.
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    /// Weight of one piece in grams, if it is counted in pieces.
    pub piece_g: Option<f64>,
    pub created_at: DateTime<Utc>,
}

impl Ingredient {
    /// Macros for a quantity in grams.
    pub fn for_grams(&self, grams: f64) -> Macros {
        let k = grams / 100.0;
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
    /// Energy per 100 g, in kcal.
    pub kcal: f64,
    /// Protein per 100 g, in grams.
    pub protein: f64,
    /// Carbohydrates per 100 g, in grams.
    pub carbs: f64,
    /// Fat per 100 g, in grams.
    pub fat: f64,
    /// Weight of one piece in grams (e.g. 60 for an egg), if it is counted in pieces.
    pub piece_g: Option<f64>,
}

/// Partial update: absent = unchanged.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IngredientPatch {
    /// Name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// Energy per 100 g, in kcal.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub kcal: Option<f64>,
    /// Protein per 100 g, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub protein: Option<f64>,
    /// Carbohydrates per 100 g, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub carbs: Option<f64>,
    /// Fat per 100 g, in grams.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub fat: Option<f64>,
    /// Weight of one piece in grams. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<f64>")]
    pub piece_g: Option<Option<f64>>,
}

const COLS: &str = "id, name, kcal, protein, carbs, fat, piece_g, created_at";

fn check_per_100g(field: &str, v: f64, max: f64) -> Result<f64> {
    let v = check_amount(field, v)?;
    if v > max {
        return invalid(format!("{field} per 100 g cannot exceed {max}"));
    }
    Ok(v)
}

fn check_piece(v: Option<f64>) -> Result<Option<f64>> {
    match v {
        Some(p) if !(p.is_finite() && p > 0.0) => invalid("piece_g must be > 0"),
        v => Ok(v),
    }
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
        "INSERT INTO ingredients (user_id, name, kcal, protein, carbs, fat, piece_g)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLS}"
    );
    sqlx::query_as(&q)
        .bind(user)
        .bind(check_name(&i.name)?)
        .bind(check_per_100g("kcal", i.kcal, 900.0)?)
        .bind(check_per_100g("protein", i.protein, 100.0)?)
        .bind(check_per_100g("carbs", i.carbs, 100.0)?)
        .bind(check_per_100g("fat", i.fat, 100.0)?)
        .bind(check_piece(i.piece_g)?)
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

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: IngredientPatch) -> Result<Ingredient> {
    let cur = get(pool, user, id).await?;
    let q = format!(
        "UPDATE ingredients SET name = $3, kcal = $4, protein = $5, carbs = $6, fat = $7, piece_g = $8
         WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let pick = |f: &str, v: Option<f64>, d: f64, max: f64| {
        v.map(|v| check_per_100g(f, v, max))
            .transpose()
            .map(|v| v.unwrap_or(d))
    };
    sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(match p.name {
            Some(n) => check_name(&n)?,
            None => cur.name,
        })
        .bind(pick("kcal", p.kcal, cur.kcal, 900.0)?)
        .bind(pick("protein", p.protein, cur.protein, 100.0)?)
        .bind(pick("carbs", p.carbs, cur.carbs, 100.0)?)
        .bind(pick("fat", p.fat, cur.fat, 100.0)?)
        .bind(match p.piece_g {
            Some(v) => check_piece(v)?,
            None => cur.piece_g,
        })
        .fetch_one(pool)
        .await
        .map_err(conflict)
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
