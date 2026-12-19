//! Recipe types: what is read back and what the API / MCP accept.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{Macros, Slot};
use crate::own_foods::Unit;

/// A line of a recipe: its own copy of a food's values, and a quantity.
#[derive(Debug, Clone, Serialize)]
pub struct RecipeItem {
    /// Stable id of the line (steps point at it; give it back in `items` to keep the line).
    pub id: Uuid,
    pub name: String,
    /// Grams or pieces.
    pub unit: Unit,
    /// In the line's unit.
    pub quantity: f64,
    /// Values per 100 g (unit g) or per piece (unit piece).
    pub per_unit: Macros,
    /// For this quantity.
    pub macros: Macros,
    /// Reference food the values were copied from; null when typed, or gone from the table.
    pub food: Option<Source<i32>>,
    /// Weight of one piece in grams, for a line by piece copied from a reference food.
    pub piece_grams: Option<f64>,
    /// Own food the values were copied from; null when typed, or since deleted.
    pub own_food: Option<Source<Uuid>>,
    /// The values were changed by hand after being copied.
    pub edited: bool,
}

/// Where a line's values came from (informative: the line keeps its own copy).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source<T> {
    pub id: T,
    pub name: String,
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
    /// The recipe line used.
    pub item_id: Uuid,
    pub name: String,
    pub unit: Unit,
    /// Partial quantity in the line's unit; null = the line's whole quantity.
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
    /// Lines of this recipe (by position in `items`) used in this step.
    #[serde(default)]
    pub items: Vec<StepItemInput>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepItemInput {
    /// Position of the line in the recipe's `items`, from 0 (the new list when `items` is given
    /// in the same call, else the current one). Give `item` or `item_id`.
    #[serde(default)]
    pub item: Option<usize>,
    /// Id of an existing line of the recipe (safer than a position when only the steps change).
    #[serde(default)]
    pub item_id: Option<Uuid>,
    /// Quantity used in this step, a whole number in the line's unit (grams or pieces), when it
    /// is split over several steps; omit when the step uses all of it. The partial quantities of
    /// a line add up to at most its quantity.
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

/// A recipe line. Its values are copied: from a reference food (`food_id`), from one of the
/// user's own foods (`own_food_id`), or typed (`kcal`, `protein`, `carbs`, `fat`, all four). An
/// existing line given by `id` keeps its values unless new ones (or a source) are given.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemInput {
    /// Id of an existing line of this recipe, to keep it (the steps using it follow).
    #[serde(default)]
    pub id: Option<Uuid>,
    /// Quantity in the line's unit, a whole number: grams (unit g) or pieces (unit piece).
    pub quantity: f64,
    /// Name shown in the recipe, e.g. "Riz basmati"; default: the food's name.
    #[serde(default)]
    pub name: Option<String>,
    /// "g": by weight, values per 100 g. "piece": counted (eggs, onions, garlic cloves), values
    /// per piece. Default: the source's unit, else g.
    #[serde(default)]
    pub unit: Option<Unit>,
    /// Reference food code (search_foods): its values are copied (when no kcal… are given) and
    /// it is kept as the line's origin.
    #[serde(default)]
    pub food_id: Option<i32>,
    /// With food_id and unit piece: weight of one piece in grams (e.g. 50 for an egg).
    #[serde(default)]
    pub piece_grams: Option<f64>,
    /// One of the user's own foods (list_own_foods): its values are copied (when no kcal… are
    /// given) and it is kept as the line's origin.
    #[serde(default)]
    pub own_food_id: Option<Uuid>,
    /// Energy in kcal per 100 g (unit g) or per piece (unit piece). Give all four values to type
    /// them (estimates, or a correction of the copied ones), or none.
    #[serde(default)]
    pub kcal: Option<f64>,
    /// Protein in grams, per 100 g or per piece.
    #[serde(default)]
    pub protein: Option<f64>,
    /// Carbohydrates in grams, per 100 g or per piece.
    #[serde(default)]
    pub carbs: Option<f64>,
    /// Fat in grams, per 100 g or per piece.
    #[serde(default)]
    pub fat: Option<f64>,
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
    /// Lines (ingredients with their values and quantities), in order.
    pub items: Vec<ItemInput>,
    /// Method as an ordered list of steps, one short instruction each (max 100 steps of 1000
    /// characters). A step is a string, or `{ text, items }` to list the lines it uses.
    #[serde(default)]
    pub steps: Vec<StepInput>,
}

/// Partial update: absent = unchanged. `items` replaces the whole list (give the `id` of the
/// lines to keep).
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
    /// The full new list of lines; existing ones given by `id` (with just their `quantity` to keep
    /// their values), new ones without.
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
