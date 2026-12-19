//! Importing a whole recipe at once (from a text the agent read): each ingredient becomes a line
//! with values copied from a reference food or one of the user's own foods, or estimated; steps
//! name the ingredients they use. One transaction; a dry run does the same and rolls back.

use std::collections::HashMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::{invalid, Result};
use crate::model::Slot;
use crate::own_foods::{normalize_name, Unit};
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
    /// Name shown in the recipe, e.g. "Lentilles corail"; each name once per import.
    pub name: String,
    /// "g" (default): weighed, quantity in grams (convert spoons, cups… to grams). "piece":
    /// counted (eggs, onions, garlic cloves), quantity in pieces.
    #[serde(default)]
    pub unit: Unit,
    /// Quantity in the unit, a whole number: grams, or pieces (round to the nearest one).
    pub quantity: f64,
    /// Reference food code (search_foods) to copy the values from.
    #[serde(default)]
    pub food_id: Option<i32>,
    /// With food_id and unit piece: weight of one piece in grams (e.g. 50 for an egg).
    #[serde(default)]
    pub piece_grams: Option<f64>,
    /// One of the user's own foods (list_own_foods) to copy the values from.
    #[serde(default)]
    pub own_food_id: Option<Uuid>,
    /// Energy in kcal per 100 g (unit g) or per piece (unit piece), when neither food_id nor
    /// own_food_id fits: an estimate, say so.
    pub kcal: Option<f64>,
    /// Protein in grams, per 100 g or per piece.
    pub protein: Option<f64>,
    /// Carbohydrates in grams, per 100 g or per piece.
    pub carbs: Option<f64>,
    /// Fat in grams, per 100 g or per piece.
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
    /// Lines whose values were typed (estimates): tell the user, they may correct them.
    pub estimated: Vec<String>,
}

pub async fn import_recipe(pool: &PgPool, user: Uuid, r: ImportRecipe) -> Result<ImportResult> {
    // Position of each ingredient, by normalised name, for the steps.
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut estimated = Vec::new();
    let mut items = Vec::with_capacity(r.ingredients.len());
    for (n, i) in r.ingredients.into_iter().enumerate() {
        let key = normalize_name(&i.name);
        if key.is_empty() {
            return invalid(format!("ingredient {}: name must not be empty", n + 1));
        }
        if index.insert(key, n).is_some() {
            return invalid(format!(
                "ingredient {}: \"{}\" is already listed; give each ingredient once with its total quantity",
                n + 1,
                i.name.trim()
            ));
        }
        let typed = [i.kcal, i.protein, i.carbs, i.fat]
            .iter()
            .any(Option::is_some);
        if typed && (i.food_id.is_some() || i.own_food_id.is_some()) {
            return invalid(format!(
                "\"{}\": give either a food_id / own_food_id or values, not both",
                i.name.trim()
            ));
        }
        if !typed && i.food_id.is_none() && i.own_food_id.is_none() {
            return invalid(format!(
                "\"{}\": give a food_id (search_foods), an own_food_id, or its kcal, protein, carbs and fat (per 100 g, or per piece with unit \"piece\")",
                i.name.trim()
            ));
        }
        if typed {
            estimated.push(i.name.trim().to_string());
        }
        items.push(ItemInput {
            id: None,
            quantity: i.quantity,
            name: Some(i.name),
            unit: Some(i.unit),
            food_id: i.food_id,
            piece_grams: i.piece_grams,
            own_food_id: i.own_food_id,
            kcal: i.kcal,
            protein: i.protein,
            carbs: i.carbs,
            fat: i.fat,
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
                    .map(|si| match index.get(&normalize_name(&si.name)) {
                        Some(&item) => Ok(StepItemInput {
                            item: Some(item),
                            item_id: None,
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
    let mut tx = pool.begin().await?;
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
        estimated,
    })
}
