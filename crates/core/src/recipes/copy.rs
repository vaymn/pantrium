//! Duplicating a recipe to make a variant.

use std::collections::HashSet;

use sqlx::PgPool;
use uuid::Uuid;

use super::{get_in, DuplicateRecipe, Recipe};
use crate::error::{invalid, Error, Result};
use crate::model::{check_name, NAME_MAX};

/// "<base> (copie)", then "(copie 2)", "(copie 3)"… : the first one not in `taken` (lowercase).
/// A previous copy suffix is dropped from the base, and the base is shortened to fit NAME_MAX.
fn copy_name(name: &str, taken: &HashSet<String>) -> Result<String> {
    let mut base = name.trim();
    if let Some(i) = base.rfind(" (copie") {
        let rest = &base[i + " (copie".len()..];
        let num = rest.strip_suffix(')').map(|n| n.trim());
        if num.is_some_and(|n| n.is_empty() || n.chars().all(|c| c.is_ascii_digit())) && i > 0 {
            base = &base[..i];
        }
    }
    // `taken.len() + 1` distinct candidates: one of them is free.
    (1..=taken.len() + 1)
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
        .ok_or_else(|| Error::Internal("no free copy name".into()))
}

/// Copies a recipe with its lines, steps and remarks, in one transaction.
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
    let taken: HashSet<String> =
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
        None => copy_name(&src, &taken)?,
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
    // New lines with new ids; step mentions follow them by position.
    sqlx::query(
        "INSERT INTO recipe_items (recipe_id, position, name, unit, quantity, kcal, protein, carbs,
           fat, food_id, piece_grams, own_food_id, edited)
         SELECT $2, position, name, unit, quantity, kcal, protein, carbs, fat, food_id, piece_grams,
           own_food_id, edited FROM recipe_items WHERE recipe_id = $1",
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
        "INSERT INTO recipe_step_items (recipe_id, step_position, position, item_id, quantity)
         SELECT $2, si.step_position, si.position, n.id, si.quantity
         FROM recipe_step_items si
         JOIN recipe_items o ON o.id = si.item_id
         JOIN recipe_items n ON n.recipe_id = $2 AND n.position = o.position
         WHERE si.recipe_id = $1",
    )
    .bind(d.recipe_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let recipe = get_in(&mut tx, user, id).await?;
    tx.commit().await?;
    Ok(recipe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy_name(name: &str, taken: &HashSet<String>) -> String {
        super::copy_name(name, taken).unwrap()
    }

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
