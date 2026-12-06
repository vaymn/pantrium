//! Ingredients, recipes, importing and cooking them.

use pantrium_core::{foods, import, ingredients, recipes};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router, ErrorData as McpError, RoleServer,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{reply, IdArg, Pantrium};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateIngredient {
    pub id: Uuid,
    /// Only the fields to change.
    pub changes: ingredients::IngredientPatch,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRecipe {
    pub id: Uuid,
    /// Only the fields to change; `items` replaces the whole list.
    pub changes: recipes::RecipePatch,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchFoods {
    /// Food name in French, e.g. "riz basmati cuit", "oeuf". Every word must appear in the name
    /// (case and accents ignored): use few, plain words.
    pub query: String,
    /// Maximum results (default 10, at most 50).
    #[serde(default)]
    pub limit: Option<i64>,
}

#[tool_router(router = recipe_tools, vis = "pub(crate)")]
impl Pantrium {
    #[tool(
        description = "List the user's ingredients with their unit (g: macros per 100 g; piece: macros per piece)."
    )]
    async fn list_ingredients(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(ingredients::list(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Create an ingredient counted by weight (macros per 100 g) or by piece (macros per piece). Names are unique per user."
    )]
    async fn create_ingredient(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(i): Parameters<ingredients::NewIngredient>,
    ) -> Result<CallToolResult, McpError> {
        reply(ingredients::create(&self.pool, self.uid(&ctx)?, i).await)
    }

    #[tool(
        description = "Search the reference food table (Anses Ciqual, French generic foods): code, name, group, kcal/protein/carbs/fat per 100 g, and `incomplete` when Ciqual lacks a value (counted as 0). Use it before estimating the macros of a generic ingredient."
    )]
    async fn search_foods(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<SearchFoods>,
    ) -> Result<CallToolResult, McpError> {
        self.uid(&ctx)?;
        reply(foods::search(&self.pool, &a.query, a.limit.unwrap_or(10)).await)
    }

    #[tool(
        description = "Create an ingredient from a reference food (search_foods): its values are copied (per 100 g, or per piece with unit piece and piece_grams). Returns the user's ingredient of the same name instead when there is one."
    )]
    async fn create_ingredient_from_food(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(i): Parameters<ingredients::NewIngredientFromFood>,
    ) -> Result<CallToolResult, McpError> {
        reply(ingredients::create_from_food(&self.pool, self.uid(&ctx)?, i).await)
    }

    #[tool(description = "Change some fields of an ingredient. Recipes using it are recomputed.")]
    async fn update_ingredient(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<UpdateIngredient>,
    ) -> Result<CallToolResult, McpError> {
        reply(ingredients::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(description = "Delete an ingredient (refused while a recipe uses it).")]
    async fn delete_ingredient(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            ingredients::delete(&self.pool, self.uid(&ctx)?, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "List recipes with their ingredients, steps, total and per-portion macros."
    )]
    async fn list_recipes(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::list(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Create a recipe from existing ingredients (a quantity each, in the ingredient's unit), the number of portions it makes and its ordered steps."
    )]
    async fn create_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(r): Parameters<recipes::NewRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::create(&self.pool, self.uid(&ctx)?, r).await)
    }

    #[tool(
        description = "Change some fields of a recipe; `items` and `steps` each replace the whole list."
    )]
    async fn update_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<UpdateRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(
        description = "Copy a recipe (ingredients, steps, remarks) to make a variant; then change the copy with update_recipe. Default name \"<name> (copie)\"."
    )]
    async fn duplicate_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(d): Parameters<recipes::DuplicateRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::duplicate(&self.pool, self.uid(&ctx)?, d).await)
    }

    #[tool(
        description = "Import a complete recipe in one go: reuses the user's ingredients by name (ignoring case and accents), creates the missing ones with the given per-100 g macros, then creates the recipe with its steps. All or nothing. dry_run returns the result without saving. The reply lists the created and reused ingredients."
    )]
    async fn import_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(r): Parameters<import::ImportRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(import::import_recipe(&self.pool, self.uid(&ctx)?, r).await)
    }

    #[tool(description = "Delete a recipe. Dishes already cooked from it are kept.")]
    async fn delete_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            recipes::delete(&self.pool, self.uid(&ctx)?, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Cook a recipe: creates a batch dish with the recipe's totals (× scale) divided into the portions made."
    )]
    async fn cook_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(c): Parameters<recipes::CookRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::cook(&self.pool, self.uid(&ctx)?, c).await)
    }
}
