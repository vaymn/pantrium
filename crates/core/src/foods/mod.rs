//! Foods: the reference table ([`ciqual`], shared by every user, read-only) and the user's own
//! foods ([`own`]). Recipe lines copy their values, so changing or deleting a food never changes a
//! recipe. Both are searched together by [`search`].

pub mod ciqual;
pub mod own;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Result};
use crate::model::check_amount;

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
    pub(crate) fn limits(self) -> (f64, f64) {
        match self {
            Unit::G => (900.0, 100.0),
            Unit::Piece => (2000.0, 200.0),
        }
    }

    pub(crate) fn per_label(self) -> &'static str {
        match self {
            Unit::G => "per 100 g",
            Unit::Piece => "per piece",
        }
    }
}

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

/// Foods matching a search: the user's own ones and the reference ones.
#[derive(Debug, Serialize)]
pub struct Found {
    /// The user's own foods matching (use with own_food_id).
    pub own: Vec<own::OwnFood>,
    /// Reference foods (use with food_id).
    pub foods: Vec<ciqual::Food>,
}

/// Every word of the query in the name (case and accents ignored), at most `limit` (1–50) of each.
pub async fn search(pool: &PgPool, user: Uuid, query: &str, limit: i64) -> Result<Found> {
    let limit = limit.clamp(1, 50);
    Ok(Found {
        own: own::search(pool, user, query, limit as usize).await?,
        foods: ciqual::search(pool, query, limit).await?,
    })
}
