//! Importing a whole recipe at once (from a text the agent read): existing ingredients are reused
//! by normalised name, missing ones are created with the given macros, then the recipe is created,
//! all in one transaction. A dry run does the same and rolls back.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Result};
use crate::ingredients::{self, normalize_name, Ingredient, NewIngredient};
use crate::model::Slot;
use crate::recipes::{self, ItemInput, NewRecipe, Recipe, StepDetail, StepInput, StepItemInput};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportRecipe {
    /// e.g. "Dahl de lentilles corail".
    pub name: String,
    /// Number of portions the recipe makes, in steps of 0.5.
    pub portions: f64,
    /// Usual moment of the day, given to the dishes cooked from it.
    pub default_slot: Option<Slot>,
    /// Remarks, free text (tips, storage, variants, source); the method goes in `steps`.
    #[serde(default)]
    pub description: String,
    /// Ingredients in order, quantities in grams.
    pub ingredients: Vec<ImportIngredient>,
    /// Method, in order. A step is a string, or `{ text, ingredients: [{ name, grams? }] }` naming
    /// ingredients of this import that the step uses.
    #[serde(default)]
    pub steps: Vec<ImportStep>,
    /// true: check and return what would be created, without saving anything.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportIngredient {
    /// Ingredient name, matched to the user's ingredients ignoring case and accents; reuse the
    /// user's naming when list_ingredients shows a match.
    pub name: String,
    /// Quantity in grams (convert pieces, spoons, cups… to grams).
    pub grams: f64,
    /// Energy per 100 g, in kcal. Needed only for a new ingredient (ignored when it exists).
    pub kcal: Option<f64>,
    /// Protein per 100 g, in grams. Needed only for a new ingredient.
    pub protein: Option<f64>,
    /// Carbohydrates per 100 g, in grams. Needed only for a new ingredient.
    pub carbs: Option<f64>,
    /// Fat per 100 g, in grams. Needed only for a new ingredient.
    pub fat: Option<f64>,
    /// Weight of one piece in grams for a new ingredient counted in pieces (e.g. 60 for an egg).
    pub piece_g: Option<f64>,
}

#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub enum ImportStep {
    Text(String),
    Detailed(ImportStepDetail),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportStepDetail {
    /// The instruction.
    pub text: String,
    /// Ingredients of this import (by name) used in this step.
    #[serde(default)]
    pub ingredients: Vec<ImportStepIngredient>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportStepIngredient {
    /// Name as given in `ingredients`.
    pub name: String,
    /// Grams used in this step when the ingredient is split over several steps; omit otherwise.
    pub grams: Option<f64>,
}

// Hand-written so a malformed object step reports its real error (see recipes::StepInput).
impl<'de> Deserialize<'de> for ImportStep {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        match serde_json::Value::deserialize(d)? {
            serde_json::Value::String(s) => Ok(ImportStep::Text(s)),
            v @ serde_json::Value::Object(_) => ImportStepDetail::deserialize(v)
                .map(ImportStep::Detailed)
                .map_err(|e| D::Error::custom(format!("step: {e}"))),
            _ => Err(D::Error::custom(
                "a step is a string or an object { text, ingredients }",
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    /// true: nothing was saved (ids are not real).
    pub dry_run: bool,
    pub recipe: Recipe,
    /// Ingredients created with the given (estimated) macros: tell the user, they may correct them.
    pub created: Vec<Ingredient>,
    /// Existing ingredients reused, with the name given in the import.
    pub reused: Vec<Reused>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reused {
    pub given: String,
    pub ingredient: Ingredient,
}

pub async fn import_recipe(pool: &PgPool, user: Uuid, r: ImportRecipe) -> Result<ImportResult> {
    let mut tx = pool.begin().await?;
    let mut known = ingredients::by_normalized_name(&mut *tx, user).await?;
    // Ingredient id for each normalised name of this import.
    let mut ids: HashMap<String, Uuid> = HashMap::new();
    let (mut created, mut reused) = (Vec::new(), Vec::new());
    let mut items = Vec::with_capacity(r.ingredients.len());
    for (n, i) in r.ingredients.iter().enumerate() {
        let key = normalize_name(&i.name);
        if key.is_empty() {
            return invalid(format!("ingredient {}: name must not be empty", n + 1));
        }
        if ids.contains_key(&key) {
            return invalid(format!(
                "ingredient {}: \"{}\" is already listed; give each ingredient once with its total grams",
                n + 1,
                i.name.trim()
            ));
        }
        let id = match known.get(&key) {
            Some(existing) => {
                reused.push(Reused {
                    given: i.name.trim().to_string(),
                    ingredient: existing.clone(),
                });
                existing.id
            }
            None => {
                let (Some(kcal), Some(protein), Some(carbs), Some(fat)) =
                    (i.kcal, i.protein, i.carbs, i.fat)
                else {
                    return invalid(format!(
                        "\"{}\" is a new ingredient: give its kcal, protein, carbs and fat per 100 g",
                        i.name.trim()
                    ));
                };
                let new = NewIngredient {
                    name: i.name.clone(),
                    kcal,
                    protein,
                    carbs,
                    fat,
                    piece_g: i.piece_g,
                };
                let ing = ingredients::insert(&mut *tx, user, new)
                    .await
                    .map_err(|e| prefix(e, &i.name))?;
                known.insert(key.clone(), ing.clone());
                created.push(ing.clone());
                ing.id
            }
        };
        ids.insert(key, id);
        items.push(ItemInput {
            ingredient_id: id,
            grams: i.grams,
        });
    }
    let steps = r
        .steps
        .into_iter()
        .enumerate()
        .map(|(n, s)| match s {
            ImportStep::Text(t) => Ok(StepInput::Text(t)),
            ImportStep::Detailed(d) => Ok(StepInput::Detailed(StepDetail {
                text: d.text,
                items: d
                    .ingredients
                    .into_iter()
                    .map(|si| match ids.get(&normalize_name(&si.name)) {
                        Some(id) => Ok(StepItemInput {
                            ingredient_id: *id,
                            grams: si.grams,
                        }),
                        None => invalid(format!(
                            "step {}: \"{}\" is not in the ingredients",
                            n + 1,
                            si.name.trim()
                        )),
                    })
                    .collect::<Result<_>>()?,
            })),
        })
        .collect::<Result<Vec<_>>>()?;
    let recipe = recipes::create_in(
        &mut tx,
        user,
        NewRecipe {
            name: r.name,
            description: r.description,
            portions: r.portions,
            default_slot: r.default_slot,
            items,
            steps,
        },
    )
    .await?;
    if r.dry_run {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    Ok(ImportResult {
        dry_run: r.dry_run,
        recipe,
        created,
        reused,
    })
}

/// Names the ingredient in a validation error, so the agent knows which one to fix.
fn prefix(e: crate::Error, name: &str) -> crate::Error {
    match e {
        crate::Error::Validation(m) => {
            crate::Error::Validation(format!("\"{}\": {m}", name.trim()))
        }
        e => e,
    }
}
