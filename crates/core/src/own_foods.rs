//! The user's own foods: a personal catalogue of foods the reference table (Ciqual) lacks
//! (branded products, home-made bases…). Recipes copy their values when they use one, so
//! editing or deleting an own food never changes a recipe.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use crate::db::{fetch_owned, Lock};
use crate::error::{invalid, Error, Result};
use crate::model::{check_amount, check_name};

/// How a food is counted.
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
pub struct OwnFood {
    pub id: Uuid,
    pub name: String,
    pub unit: Unit,
    /// Per 100 g, or per piece when unit = piece.
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewOwnFood {
    /// e.g. "Skyr nature Siggi's", "Pâte à pizza maison".
    pub name: String,
    /// "g" (default): by weight, macros per 100 g, recipe quantities in grams. "piece": counted
    /// (a bar, a pot), macros per piece, recipe quantities in pieces.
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
pub struct OwnFoodPatch {
    /// Name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// "g" or "piece"; give the macros for the new unit in the same call. Recipes are not
    /// affected (they keep the values they copied).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Unit")]
    pub unit: Option<Unit>,
    /// Energy in kcal, per 100 g or per piece (the food's unit).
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

pub(crate) const COLS: &str = "id, name, unit, kcal, protein, carbs, fat, created_at";

/// A macro value for the unit's reference quantity (100 g or one piece).
pub(crate) fn check_macro(field: &str, v: f64, unit: Unit) -> Result<f64> {
    let v = check_amount(field, v)?;
    let (kcal_max, g_max) = unit.limits();
    let max = if field == "kcal" { kcal_max } else { g_max };
    if v > max {
        return invalid(format!("{field} {} cannot exceed {max}", unit.per_label()));
    }
    Ok(v)
}

/// Unique names per user: report the conflict instead of a database error.
pub(crate) fn conflict(e: sqlx::Error) -> Error {
    match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => {
            Error::Conflict("one of your foods already has this name".into())
        }
        _ => Error::Db(e),
    }
}

pub async fn create(pool: &PgPool, user: Uuid, i: NewOwnFood) -> Result<OwnFood> {
    let mut tx = pool.begin().await?;
    lock_names(&mut tx, user).await?;
    ensure_unique_name(&mut tx, user, &check_name(&i.name)?, None).await?;
    let ing = insert(&mut *tx, user, i).await?;
    tx.commit().await?;
    Ok(ing)
}

/// Serialises the user's creations and renames until the end of the transaction, so the name
/// checks below stay true until the write. Take it before any row lock.
async fn lock_names(conn: &mut PgConnection, user: Uuid) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1::text || '/own_foods'))")
        .bind(user)
        .execute(conn)
        .await?;
    Ok(())
}

/// Names are unique per user ignoring case, accents and ligatures ([`normalize_name`]): "Œufs"
/// and "oeufs" are the same food. `except`: the food being renamed. Under [`lock_names`].
async fn ensure_unique_name(
    conn: &mut PgConnection,
    user: Uuid,
    name: &str,
    except: Option<Uuid>,
) -> Result<()> {
    let names: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, name FROM own_foods WHERE user_id = $1")
            .bind(user)
            .fetch_all(conn)
            .await?;
    let key = normalize_name(name);
    match names
        .into_iter()
        .find(|(id, n)| Some(*id) != except && normalize_name(n) == key)
    {
        Some((_, n)) => Err(name_taken(&n)),
        None => Ok(()),
    }
}

fn name_taken(existing: &str) -> Error {
    Error::Conflict(format!(
        "one of your foods already has this name: \"{existing}\""
    ))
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

async fn insert(db: impl PgExecutor<'_>, user: Uuid, i: NewOwnFood) -> Result<OwnFood> {
    let q = format!(
        "INSERT INTO own_foods (user_id, name, unit, kcal, protein, carbs, fat)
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

pub async fn get(db: impl PgExecutor<'_>, user: Uuid, id: Uuid) -> Result<OwnFood> {
    fetch_owned(db, "own_foods", COLS, user, id, Lock::No).await
}

pub async fn list(pool: &PgPool, user: Uuid) -> Result<Vec<OwnFood>> {
    let q = format!("SELECT {COLS} FROM own_foods WHERE user_id = $1 ORDER BY lower(name)");
    Ok(sqlx::query_as(&q).bind(user).fetch_all(pool).await?)
}

pub async fn update(pool: &PgPool, user: Uuid, id: Uuid, p: OwnFoodPatch) -> Result<OwnFood> {
    let mut tx = pool.begin().await?;
    if p.name.is_some() {
        lock_names(&mut tx, user).await?; // before the row lock, like creations
    }
    let cur: OwnFood = fetch_owned(&mut *tx, "own_foods", COLS, user, id, Lock::ForUpdate).await?;
    let name = p.name.as_deref().map(check_name).transpose()?;
    // Forms send the name every time: only a different name is checked, so two near-duplicates
    // created before the rule (e.g. "Creme" and "Crème") can still be edited.
    if let Some(n) = name
        .as_deref()
        .filter(|n| normalize_name(n) != normalize_name(&cur.name))
    {
        ensure_unique_name(&mut tx, user, n, Some(id)).await?;
    }
    let unit = p.unit.unwrap_or(cur.unit);
    // Values sent are checked; stored ones too when the unit changes (they must fit the new one).
    let pick = |f: &str, v: Option<f64>, d: f64| match v {
        Some(v) => check_macro(f, v, unit),
        None if unit != cur.unit => check_macro(f, d, unit),
        None => Ok(d),
    };
    let q = format!(
        "UPDATE own_foods SET name = $3, unit = $4, kcal = $5, protein = $6, carbs = $7, fat = $8
         WHERE user_id = $1 AND id = $2 RETURNING {COLS}"
    );
    let ing = sqlx::query_as(&q)
        .bind(user)
        .bind(id)
        .bind(name.unwrap_or(cur.name))
        .bind(unit)
        .bind(pick("kcal", p.kcal, cur.kcal)?)
        .bind(pick("protein", p.protein, cur.protein)?)
        .bind(pick("carbs", p.carbs, cur.carbs)?)
        .bind(pick("fat", p.fat, cur.fat)?)
        .fetch_one(&mut *tx)
        .await
        .map_err(conflict)?;
    tx.commit().await?;
    Ok(ing)
}

/// Recipes that copied this food keep their values (their origin becomes empty).
pub async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<()> {
    crate::db::delete_owned(pool, "own_foods", user, id).await
}

/// The user's foods whose name contains every word of the query (case and accents ignored),
/// those starting with it first. Fewer than 2 characters: nothing.
pub async fn search(pool: &PgPool, user: Uuid, query: &str, limit: usize) -> Result<Vec<OwnFood>> {
    let key = normalize_name(query);
    if key.chars().count() < 2 {
        return Ok(vec![]);
    }
    let words: Vec<&str> = key.split(' ').collect();
    let mut found: Vec<(bool, OwnFood)> = list(pool, user)
        .await?
        .into_iter()
        .filter_map(|f| {
            let name = normalize_name(&f.name);
            words
                .iter()
                .all(|w| name.contains(w))
                .then(|| (!name.starts_with(&key), f))
        })
        .collect();
    found.sort_by_key(|(later, f)| (*later, f.name.chars().count()));
    Ok(found.into_iter().take(limit).map(|(_, f)| f).collect())
}
