//! Ordered steps of a recipe and the ingredients each one uses.

use std::collections::HashMap;

use sqlx::PgConnection;
use uuid::Uuid;

use super::{check_quantity, fmt_quantity, Step, StepInput, StepItem};
use crate::error::{invalid, Result};
use crate::ingredients::Unit;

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
pub(super) struct CheckedStep {
    text: String,
    items: Vec<(Uuid, Option<f64>)>,
}

/// Trims the steps and drops the empty ones; refuses too many or too long steps, and checks the
/// shape of their ingredients (membership in the recipe is checked when writing).
pub(super) fn check_steps(steps: &[StepInput]) -> Result<Vec<CheckedStep>> {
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
pub(super) async fn load_steps(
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
pub(super) async fn prune_step_items(conn: &mut PgConnection, recipe: Uuid) -> Result<()> {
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

/// Replaces the steps of a recipe (already checked by `check_steps`). Their ingredients must be
/// in the recipe (written first), with partial quantities at most the recipe's.
pub(super) async fn set_steps(
    conn: &mut PgConnection,
    recipe: Uuid,
    steps: &[CheckedStep],
) -> Result<()> {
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
