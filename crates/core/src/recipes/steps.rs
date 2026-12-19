//! Ordered steps of a recipe and the lines each one uses.

use std::collections::HashMap;

use sqlx::PgConnection;
use uuid::Uuid;

use super::{check_quantity, fmt_quantity, Step, StepInput, StepItem};
use crate::error::{invalid, Result};
use crate::own_foods::Unit;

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
    item_id: Uuid,
    name: String,
    unit: Unit,
    quantity: Option<f64>,
}

pub const MAX_STEPS: usize = 100;
pub const MAX_STEP_LEN: usize = 1000;

/// A validated step, ready to store.
pub(super) struct CheckedStep {
    text: String,
    /// Lines (by position or id), with partial quantities.
    items: Vec<(LineRef, Option<f64>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum LineRef {
    At(usize),
    Id(Uuid),
}

/// Trims the steps and drops the empty ones; refuses too many or too long steps, and checks the
/// shape of their lines (their existence in the recipe is checked when writing).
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
            let r = match (it.item, it.item_id) {
                (Some(i), None) => LineRef::At(i),
                (None, Some(id)) => LineRef::Id(id),
                _ => return invalid("a step line is given by item or item_id (one of them)"),
            };
            let quantity = match it.quantity {
                Some(q) => Some(check_quantity(q)?),
                None => None,
            };
            checked.push((r, quantity));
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
        "SELECT si.recipe_id, si.step_position, si.item_id, ri.name, ri.unit, si.quantity
         FROM recipe_step_items si JOIN recipes r ON r.id = si.recipe_id JOIN recipe_items ri ON ri.id = si.item_id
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
                item_id: i.item_id,
                name: i.name,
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

/// The lines of a recipe in order: id, quantity and unit.
async fn lines(conn: &mut PgConnection, recipe: Uuid) -> Result<Vec<(Uuid, f64, Unit)>> {
    Ok(sqlx::query_as(
        "SELECT id, quantity, unit FROM recipe_items WHERE recipe_id = $1 ORDER BY position",
    )
    .bind(recipe)
    .fetch_all(&mut *conn)
    .await?)
}

/// After the lines changed (removed lines already took their step mentions with them): partial
/// quantities of a line that add up to more than its new quantity become "all of it".
pub(super) async fn prune_step_items(conn: &mut PgConnection, recipe: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE recipe_step_items si SET quantity = NULL WHERE si.recipe_id = $1 AND si.quantity IS NOT NULL
         AND (SELECT sum(o.quantity) FROM recipe_step_items o WHERE o.item_id = si.item_id)
           > (SELECT ri.quantity FROM recipe_items ri WHERE ri.id = si.item_id)",
    )
    .bind(recipe)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Replaces the steps of a recipe (already checked by `check_steps`). Their lines must be in the
/// recipe (written first), with partial quantities at most the line's.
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
    let lines = lines(conn, recipe).await?;
    let mut parts: HashMap<Uuid, f64> = HashMap::new();
    let (mut step_pos, mut pos, mut ids, mut quantities) = (vec![], vec![], vec![], vec![]);
    for (n, s) in steps.iter().enumerate() {
        let mut in_step = Vec::new();
        for (k, (r, g)) in s.items.iter().enumerate() {
            let found = match r {
                LineRef::At(i) => lines.get(*i),
                LineRef::Id(id) => lines.iter().find(|l| l.0 == *id),
            };
            let Some(&(id, total, unit)) = found else {
                return invalid(match r {
                    LineRef::At(i) => format!(
                        "step {}: item {i} is not a line of the recipe (it has {}, from 0)",
                        n + 1,
                        lines.len()
                    ),
                    LineRef::Id(id) => format!("step {}: line {id} is not in the recipe", n + 1),
                });
            };
            if in_step.contains(&id) {
                return invalid(format!(
                    "step {}: a line is listed twice in the same step",
                    n + 1
                ));
            }
            in_step.push(id);
            if let Some(g) = g {
                let sum = parts.entry(id).or_default();
                *sum += g;
                if *sum > total + 1e-9 {
                    return invalid(format!(
                        "step {}: the partial quantities of this line add up to more than its {}",
                        n + 1,
                        fmt_quantity(total, unit)
                    ));
                }
            }
            step_pos.push(n as i32);
            pos.push(k as i32);
            ids.push(id);
            quantities.push(*g);
        }
    }
    sqlx::query(
        "INSERT INTO recipe_step_items (recipe_id, step_position, position, item_id, quantity)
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
