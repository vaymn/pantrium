//! Importing a whole recipe at once (from a text the agent read): existing ingredients are reused
//! by normalised name, missing ones are created with the given macros, then the recipe is created,
//! all in one transaction. A dry run does the same and rolls back.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Result};
use crate::ingredients::{self, normalize_name, Ingredient, NewIngredient, Unit};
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
    /// Ingredients in order, each with its quantity in its unit (grams or pieces).
    pub ingredients: Vec<ImportIngredient>,
    /// Method, in order. A step is a string, or `{ text, ingredients: [{ name, quantity? }] }` naming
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
    /// "g" (default): weighed, quantity in grams (convert spoons, cups… to grams). "piece":
    /// counted (eggs, onions, garlic cloves), quantity in pieces. For an existing ingredient it
    /// must be the unit it already has (see list_ingredients).
    #[serde(default)]
    pub unit: Unit,
    /// Quantity in the unit, a whole number: grams, or pieces (round to the nearest one).
    pub quantity: f64,
    /// For a new ingredient: reference food code (from search_foods) to copy its values from,
    /// instead of giving macros. Ignored when the ingredient exists.
    #[serde(default)]
    pub food_id: Option<i32>,
    /// With food_id and unit piece: weight of one piece in grams (e.g. 50 for an egg).
    #[serde(default)]
    pub piece_grams: Option<f64>,
    /// Energy in kcal per 100 g (unit g) or per piece (unit piece). Needed only for a new
    /// ingredient without food_id (ignored when it exists).
    pub kcal: Option<f64>,
    /// Protein in grams, per 100 g or per piece. Needed only for a new ingredient.
    pub protein: Option<f64>,
    /// Carbohydrates in grams, per 100 g or per piece. Needed only for a new ingredient.
    pub carbs: Option<f64>,
    /// Fat in grams, per 100 g or per piece. Needed only for a new ingredient.
    pub fat: Option<f64>,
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
    /// Quantity used in this step (in the ingredient's unit) when it is split over several steps;
    /// omit otherwise.
    pub quantity: Option<f64>,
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
    // Same lock as ingredients::create_from_food: concurrent creations of a name reuse it.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1::text || '/ingredients'))")
        .bind(user)
        .execute(&mut *tx)
        .await?;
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
                "ingredient {}: \"{}\" is already listed; give each ingredient once with its total quantity",
                n + 1,
                i.name.trim()
            ));
        }
        if i.piece_grams.is_some() && i.food_id.is_none() {
            return invalid(format!(
                "\"{}\": piece_grams is only used with food_id",
                i.name.trim()
            ));
        }
        let id = match known.get(&key) {
            Some(existing) => {
                if existing.unit != i.unit {
                    let (has, give) = match existing.unit {
                        Unit::G => ("by weight", "unit \"g\" and grams"),
                        Unit::Piece => ("by piece", "unit \"piece\" and a number of pieces"),
                    };
                    return invalid(format!(
                        "\"{}\" already exists as \"{}\", counted {has}: give {give}",
                        i.name.trim(),
                        existing.name
                    ));
                }
                reused.push(Reused {
                    given: i.name.trim().to_string(),
                    ingredient: existing.clone(),
                });
                existing.id
            }
            None if i.food_id.is_some() => {
                if [i.kcal, i.protein, i.carbs, i.fat]
                    .iter()
                    .any(Option::is_some)
                {
                    return invalid(format!(
                        "\"{}\": give either food_id or macros, not both",
                        i.name.trim()
                    ));
                }
                let from = ingredients::NewIngredientFromFood {
                    food_id: i.food_id.unwrap_or_default(),
                    name: None,
                    unit: i.unit,
                    piece_grams: i.piece_grams,
                };
                let name = crate::model::check_name(&i.name).map_err(|e| prefix(e, &i.name))?;
                let ing = ingredients::insert_from_food(&mut tx, user, &name, &from)
                    .await
                    .map_err(|e| prefix(e, &i.name))?;
                known.insert(key.clone(), ing.clone());
                created.push(ing.clone());
                ing.id
            }
            None => {
                let (Some(kcal), Some(protein), Some(carbs), Some(fat)) =
                    (i.kcal, i.protein, i.carbs, i.fat)
                else {
                    return invalid(format!(
                        "\"{}\" is a new ingredient: give a food_id (search_foods) or its kcal, protein, carbs and fat (per 100 g, or per piece with unit \"piece\")",
                        i.name.trim()
                    ));
                };
                let new = NewIngredient {
                    name: i.name.clone(),
                    unit: i.unit,
                    kcal,
                    protein,
                    carbs,
                    fat,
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
            quantity: i.quantity,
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
                            quantity: si.quantity,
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
