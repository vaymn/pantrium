//! Recipe types: what is read back and what the API / MCP accept.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ingredients::Unit;
use crate::model::{Macros, Slot};

#[derive(Debug, Clone, Serialize)]
pub struct RecipeItem {
    pub ingredient_id: Uuid,
    pub ingredient: String,
    /// The ingredient's unit: grams or pieces.
    pub unit: Unit,
    /// In the ingredient's unit.
    pub quantity: f64,
    /// For this quantity.
    pub macros: Macros,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recipe {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    /// Portions the recipe makes.
    pub portions: f64,
    pub default_slot: Option<Slot>,
    pub items: Vec<RecipeItem>,
    /// Ordered steps.
    pub steps: Vec<Step>,
    /// Whole recipe.
    pub total: Macros,
    pub per_portion: Macros,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub text: String,
    /// Recipe ingredients used in this step.
    pub items: Vec<StepItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepItem {
    pub ingredient_id: Uuid,
    pub ingredient: String,
    pub unit: Unit,
    /// Partial quantity in the ingredient's unit; null = the recipe's whole quantity of it.
    pub quantity: Option<f64>,
}

/// A step: just its text, or its text with the recipe ingredients it uses.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub enum StepInput {
    Text(String),
    Detailed(StepDetail),
}

// Hand-written instead of `#[serde(untagged)]`, which hides the actual mistake (unknown field,
// bad id) behind "did not match any variant": the agent needs it to fix its call.
impl<'de> Deserialize<'de> for StepInput {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        match serde_json::Value::deserialize(d)? {
            serde_json::Value::String(s) => Ok(StepInput::Text(s)),
            v @ serde_json::Value::Object(_) => StepDetail::deserialize(v)
                .map(StepInput::Detailed)
                .map_err(|e| D::Error::custom(format!("step: {e}"))),
            _ => Err(D::Error::custom(
                "a step is a string or an object { text, items }",
            )),
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepDetail {
    /// The instruction, e.g. "Ajouter les lentilles et couvrir d'eau".
    pub text: String,
    /// Ingredients of this recipe (by ingredient_id) used in this step.
    #[serde(default)]
    pub items: Vec<StepItemInput>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepItemInput {
    /// Must be one of the recipe's ingredients.
    pub ingredient_id: Uuid,
    /// Quantity used in this step, a whole number in the ingredient's unit (grams or pieces), when it is split
    /// over several steps; omit when the
    /// step uses all of it. The partial quantities of an ingredient add up to at most the recipe's.
    pub quantity: Option<f64>,
}

impl From<&str> for StepInput {
    fn from(s: &str) -> Self {
        StepInput::Text(s.to_string())
    }
}
impl From<String> for StepInput {
    fn from(s: String) -> Self {
        StepInput::Text(s)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemInput {
    pub ingredient_id: Uuid,
    /// Quantity in the ingredient's unit, a whole number: grams (unit g) or pieces (unit piece).
    pub quantity: f64,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRecipe {
    /// e.g. "Chili con carne".
    pub name: String,
    /// Remarks, free text (tips, storage, variants); the method goes in `steps`.
    #[serde(default)]
    pub description: String,
    /// Number of portions the recipe makes, in steps of 0.5.
    pub portions: f64,
    /// Usual moment of the day, given to the dishes cooked from it.
    pub default_slot: Option<Slot>,
    /// Ingredients and quantities, in order.
    pub items: Vec<ItemInput>,
    /// Method as an ordered list of steps, one short instruction each (max 100 steps of 1000
    /// characters). A step is a string, or `{ text, items }` to list the recipe ingredients it uses.
    #[serde(default)]
    pub steps: Vec<StepInput>,
}

/// Partial update: absent = unchanged. `items` replaces the whole list.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecipePatch {
    /// Name.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub name: Option<String>,
    /// Remarks, free text (tips, storage, variants). An empty string clears them.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "String")]
    pub description: Option<String>,
    /// Number of portions the recipe makes, in steps of 0.5.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "f64")]
    pub portions: Option<f64>,
    /// Usual moment of the day. `null` clears it.
    #[serde(default, deserialize_with = "crate::model::nullable")]
    #[schemars(with = "Option<Slot>")]
    pub default_slot: Option<Option<Slot>>,
    /// The full new list of ingredients and quantities.
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Vec<ItemInput>")]
    pub items: Option<Vec<ItemInput>>,
    /// The full new ordered list of steps (replaces the current one).
    #[serde(default, deserialize_with = "crate::model::present")]
    #[schemars(with = "Vec<StepInput>")]
    pub steps: Option<Vec<StepInput>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CookRecipe {
    pub recipe_id: Uuid,
    /// Multiplies every quantity (2 = double batch). Default 1.
    #[serde(default = "crate::model::one")]
    pub scale: f64,
    /// Portions actually made; defaults to the recipe's portions × scale.
    pub portions: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DuplicateRecipe {
    pub recipe_id: Uuid,
    /// Name of the copy; default "<name> (copie)", numbered if already taken.
    pub name: Option<String>,
}
