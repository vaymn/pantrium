//! Recipe lines: each one holds its own copy of a food's values (from a reference food, one of
//! the user's own foods, or typed), so nothing outside the recipe changes it.

use std::collections::{HashMap, HashSet};

use sqlx::PgConnection;
use uuid::Uuid;

use super::{check_quantity, ItemInput, Recipe, RecipeItem, Source};
use crate::error::{invalid, Error, Result};
use crate::foods::{check_macro, Unit};
use crate::model::{check_amount, check_name, Macros};

/// A stored line, with the names of its origins.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(super) struct ItemRow {
    pub recipe_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub unit: Unit,
    pub quantity: f64,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub food_id: Option<i32>,
    pub food_name: Option<String>,
    pub piece_grams: Option<f64>,
    pub own_food_id: Option<Uuid>,
    pub own_food_name: Option<String>,
    pub edited: bool,
}

pub(super) const ITEMS: &str = "SELECT ri.recipe_id, ri.id, ri.name, ri.unit, ri.quantity,
       ri.kcal, ri.protein, ri.carbs, ri.fat, ri.food_id, f.name AS food_name, ri.piece_grams,
       ri.own_food_id, o.name AS own_food_name, ri.edited
     FROM recipe_items ri JOIN recipes r ON r.id = ri.recipe_id
     LEFT JOIN foods f ON f.id = ri.food_id LEFT JOIN own_foods o ON o.id = ri.own_food_id
     WHERE r.user_id = $1";

impl ItemRow {
    fn values(&self) -> [f64; 4] {
        [self.kcal, self.protein, self.carbs, self.fat]
    }

    /// Unrounded macros of this line's quantity × `scale`.
    pub fn macros(&self, scale: f64) -> Macros {
        let k = self.quantity * scale / self.unit.per();
        Macros {
            kcal: self.kcal * k,
            protein: self.protein * k,
            carbs: self.carbs * k,
            fat: self.fat * k,
        }
    }

    pub fn into_item(self) -> RecipeItem {
        RecipeItem {
            macros: self.macros(1.0),
            per_unit: Macros {
                kcal: self.kcal,
                protein: self.protein,
                carbs: self.carbs,
                fat: self.fat,
            },
            food: self
                .food_id
                .zip(self.food_name)
                .map(|(id, name)| Source { id, name }),
            own_food: self
                .own_food_id
                .zip(self.own_food_name)
                .map(|(id, name)| Source { id, name }),
            id: self.id,
            name: self.name,
            unit: self.unit,
            quantity: self.quantity,
            piece_grams: self.piece_grams,
            edited: self.edited,
        }
    }
}

/// The lines of one recipe, in order.
pub(super) async fn load_items(
    conn: &mut PgConnection,
    user: Uuid,
    recipe: Uuid,
) -> Result<Vec<ItemRow>> {
    Ok(sqlx::query_as(&format!(
        "{ITEMS} AND ri.recipe_id = $2 ORDER BY ri.position"
    ))
    .bind(user)
    .bind(recipe)
    .fetch_all(conn)
    .await?)
}

/// Values of a reference food for the unit: per 100 g, or per piece of `piece_grams`.
fn food_values(
    food: &crate::foods::ciqual::Food,
    unit: Unit,
    piece_grams: Option<f64>,
) -> Result<[f64; 4]> {
    let k = match (unit, piece_grams) {
        (Unit::G, None) => 1.0,
        (Unit::G, Some(_)) => return invalid("piece_grams is only for unit piece"),
        (Unit::Piece, None) => {
            return invalid("give piece_grams, the weight of one piece in grams")
        }
        (Unit::Piece, Some(w)) => w / 100.0,
    };
    Ok([
        check_macro("kcal", food.kcal * k, unit)?,
        check_macro("protein", food.protein * k, unit)?,
        check_macro("carbs", food.carbs * k, unit)?,
        check_macro("fat", food.fat * k, unit)?,
    ])
}

fn check_piece_grams(w: f64) -> Result<f64> {
    let w = check_amount("piece_grams", w)?;
    if w <= 0.0 || w > 5000.0 {
        return invalid("piece_grams must be between 0 and 5000");
    }
    Ok(w)
}

/// A line ready to store.
struct Line {
    id: Option<Uuid>,
    name: String,
    unit: Unit,
    quantity: f64,
    values: [f64; 4],
    food_id: Option<i32>,
    piece_grams: Option<f64>,
    own_food_id: Option<Uuid>,
    edited: bool,
}

/// What a line's origin currently says: its name, unit and values (None when it is gone).
struct Copied {
    name: String,
    unit: Unit,
    values: [f64; 4],
}

async fn from_food(
    conn: &mut PgConnection,
    id: i32,
    unit: Unit,
    piece_grams: Option<f64>,
) -> Result<Option<Copied>> {
    let food = match crate::foods::ciqual::get(&mut *conn, id).await {
        Ok(f) => f,
        Err(Error::NotFound) => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(Some(Copied {
        values: food_values(&food, unit, piece_grams)?,
        name: food.name,
        unit,
    }))
}

async fn from_own_food(conn: &mut PgConnection, user: Uuid, id: Uuid) -> Result<Option<Copied>> {
    match crate::foods::own::get(&mut *conn, user, id).await {
        Ok(f) => Ok(Some(Copied {
            name: f.name,
            unit: f.unit,
            values: [f.kcal, f.protein, f.carbs, f.fat],
        })),
        Err(Error::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

fn same(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

/// Turns an input line into a stored one, copying values from its source when asked.
async fn resolve(
    conn: &mut PgConnection,
    user: Uuid,
    it: &ItemInput,
    cur: Option<&ItemRow>,
) -> Result<Line> {
    if it.food_id.is_some() && it.own_food_id.is_some() {
        return invalid("give food_id or own_food_id, not both");
    }
    if it.piece_grams.is_some() && it.food_id.is_none() {
        return invalid("piece_grams is only used with food_id");
    }
    let typed = match (it.kcal, it.protein, it.carbs, it.fat) {
        (Some(k), Some(p), Some(c), Some(f)) => Some([k, p, c, f]),
        (None, None, None, None) => None,
        _ => return invalid("give all four values (kcal, protein, carbs, fat) or none"),
    };
    // A new source given replaces the line's; otherwise an existing line keeps its own.
    let new_source = it.food_id.is_some() || it.own_food_id.is_some();
    let (mut food_id, mut own_food_id, piece_grams) = if new_source {
        (it.food_id, it.own_food_id, it.piece_grams)
    } else {
        cur.map_or((None, None, None), |c| {
            (c.food_id, c.own_food_id, c.piece_grams)
        })
    };
    let piece_grams = piece_grams.map(check_piece_grams).transpose()?;
    let unit = it
        .unit
        .or(cur.filter(|_| !new_source).map(|c| c.unit))
        .unwrap_or_default();
    // The source's current name, unit and values.
    let source = match (food_id, own_food_id) {
        (Some(id), _) => {
            let unit = match (new_source, it.unit) {
                (true, Some(u)) => u,
                (true, None) if piece_grams.is_some() => Unit::Piece,
                (true, None) => Unit::G,
                (false, _) => unit,
            };
            match from_food(conn, id, unit, piece_grams).await {
                Ok(c) => c,
                // A kept line keeps its values even if its origin no longer fits.
                Err(_) if !new_source => None,
                Err(e) => return Err(e),
            }
        }
        (None, Some(id)) => from_own_food(conn, user, id).await?,
        _ => None,
    };
    // Typed values whose origin has gone since (deleted meanwhile): kept, without the origin.
    if new_source && source.is_none() && typed.is_some() {
        (food_id, own_food_id) = (None, None);
    } else if new_source && source.is_none() {
        return match (it.food_id, it.own_food_id) {
            (Some(id), _) => invalid(format!("unknown food {id} (see the food search)")),
            _ => invalid("unknown own food"),
        };
    }
    let unit = match (&source, it.unit) {
        (Some(s), Some(u)) if new_source && typed.is_none() && s.unit != u => {
            return invalid(format!(
                "\"{}\" is counted {}: give that unit, or type the values",
                s.name,
                if s.unit == Unit::G {
                    "by weight (g)"
                } else {
                    "by piece"
                }
            ))
        }
        (Some(s), None) if new_source => s.unit,
        _ => unit,
    };
    let (values, edited) = match (typed, &source) {
        (Some(v), _) => {
            let v = [
                check_macro("kcal", v[0], unit)?,
                check_macro("protein", v[1], unit)?,
                check_macro("carbs", v[2], unit)?,
                check_macro("fat", v[3], unit)?,
            ];
            // Values sent back unchanged keep the line's mark; others are compared to the source.
            let edited = match (cur, &source) {
                (Some(c), _) if !new_source && c.unit == unit && same(v, c.values()) => c.edited,
                (_, Some(s)) => s.unit != unit || !same(v, s.values),
                (_, None) => food_id.is_some() || own_food_id.is_some(),
            };
            (v, edited)
        }
        (None, Some(s)) if new_source => (s.values, false),
        (None, _) => match cur {
            Some(c) if c.unit == unit => (c.values(), c.edited),
            Some(_) => return invalid("the unit changed: give the values for the new unit"),
            None => {
                return invalid(
                    "give food_id (search_foods), own_food_id, or the four values kcal, protein, carbs and fat",
                )
            }
        },
    };
    let name = match (&it.name, cur, &source) {
        (Some(n), _, _) => check_name(n)?,
        (None, Some(c), _) => c.name.clone(),
        (None, None, Some(s)) => s.name.clone(),
        (None, None, None) => return invalid("a typed line needs a name"),
    };
    let quantity = check_quantity(it.quantity)?;
    if unit == Unit::Piece && quantity > 1000.0 {
        return invalid("quantity cannot exceed 1000 pieces");
    }
    Ok(Line {
        id: cur.map(|c| c.id),
        name,
        unit,
        quantity,
        values,
        food_id,
        piece_grams: piece_grams.filter(|_| unit == Unit::Piece && food_id.is_some()),
        own_food_id,
        edited,
    })
}

/// Names the line in a validation error.
fn at(n: usize, e: Error) -> Error {
    match e {
        Error::Validation(m) => Error::Validation(format!("item {}: {m}", n + 1)),
        e => e,
    }
}

/// Replaces the lines of a recipe: lines given by id are kept (and updated), the others are
/// removed (with their step mentions), new ones are added.
pub(super) async fn set_items(
    conn: &mut PgConnection,
    user: Uuid,
    recipe: Uuid,
    items: &[ItemInput],
) -> Result<()> {
    let current: HashMap<Uuid, ItemRow> = load_items(conn, user, recipe)
        .await?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();
    let mut seen = HashSet::new();
    let mut lines = Vec::with_capacity(items.len());
    for (n, it) in items.iter().enumerate() {
        let cur = match it.id {
            Some(id) if !seen.insert(id) => {
                return Err(at(n, Error::Validation("this line is given twice".into())))
            }
            Some(id) => Some(
                current
                    .get(&id)
                    .ok_or_else(|| at(n, Error::Validation(format!("unknown line {id}"))))?,
            ),
            None => None,
        };
        lines.push(resolve(conn, user, it, cur).await.map_err(|e| at(n, e))?);
    }
    let kept: Vec<Uuid> = lines.iter().filter_map(|l| l.id).collect();
    // A kept line counted otherwise: its partial quantities in the steps lose their meaning.
    let recounted: Vec<Uuid> = lines
        .iter()
        .filter_map(|l| l.id.filter(|id| current[id].unit != l.unit))
        .collect();
    sqlx::query("UPDATE recipe_step_items SET quantity = NULL WHERE item_id = ANY($1)")
        .bind(&recounted)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM recipe_items WHERE recipe_id = $1 AND id <> ALL($2)")
        .bind(recipe)
        .bind(&kept)
        .execute(&mut *conn)
        .await?;
    for (pos, l) in lines.iter().enumerate() {
        sqlx::query(
            "INSERT INTO recipe_items (id, recipe_id, position, name, unit, quantity, kcal, protein,
               carbs, fat, food_id, piece_grams, own_food_id, edited)
             VALUES (coalesce($1, gen_random_uuid()), $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
             ON CONFLICT (id) DO UPDATE SET position = $3, name = $4, unit = $5, quantity = $6,
               kcal = $7, protein = $8, carbs = $9, fat = $10, food_id = $11, piece_grams = $12,
               own_food_id = $13, edited = $14",
        )
        .bind(l.id)
        .bind(recipe)
        .bind(pos as i32)
        .bind(&l.name)
        .bind(l.unit)
        .bind(l.quantity)
        .bind(l.values[0])
        .bind(l.values[1])
        .bind(l.values[2])
        .bind(l.values[3])
        .bind(l.food_id)
        .bind(l.piece_grams)
        .bind(l.own_food_id)
        .bind(l.edited)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Copies the current values of a line's origin (reference food or own food) into it again.
pub async fn refresh_item(
    pool: &sqlx::PgPool,
    user: Uuid,
    recipe: Uuid,
    item: Uuid,
) -> Result<Recipe> {
    let mut tx = pool.begin().await?;
    super::lock(&mut tx, user, recipe).await?;
    let cur = load_items(&mut tx, user, recipe)
        .await?
        .into_iter()
        .find(|r| r.id == item)
        .ok_or(Error::NotFound)?;
    let source = match (cur.food_id, cur.own_food_id) {
        (Some(id), _) => from_food(&mut tx, id, cur.unit, cur.piece_grams).await?,
        (None, Some(id)) => from_own_food(&mut tx, user, id).await?,
        (None, None) => None,
    };
    let Some(s) = source else {
        return invalid("this line has no origin to copy from");
    };
    if s.unit != cur.unit {
        return invalid(format!(
            "\"{}\" is no longer counted the same way: change the line's values by hand",
            s.name
        ));
    }
    sqlx::query(
        "UPDATE recipe_items SET kcal = $2, protein = $3, carbs = $4, fat = $5, edited = FALSE WHERE id = $1",
    )
    .bind(item)
    .bind(s.values[0])
    .bind(s.values[1])
    .bind(s.values[2])
    .bind(s.values[3])
    .execute(&mut *tx)
    .await?;
    let r = super::get_in(&mut tx, user, recipe).await?;
    tx.commit().await?;
    Ok(r)
}
