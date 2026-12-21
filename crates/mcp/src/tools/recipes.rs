//! Own foods, food search, recipes, importing and cooking them.

use pantrium_core::foods::{self, own};
use pantrium_core::recipes::{self, import};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router, ErrorData as McpError, RoleServer,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{reply, IdArg, Pantrium, Update};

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
        description = "List the user's own foods: foods the reference table lacks (branded products, home-made bases), with their unit (g: values per 100 g; piece: values per piece)."
    )]
    async fn list_own_foods(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(own::list(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Add a food the reference table lacks to the user's own foods, counted by weight (values per 100 g) or by piece (values per piece). Names are unique per user."
    )]
    async fn create_own_food(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(i): Parameters<own::NewOwnFood>,
    ) -> Result<CallToolResult, McpError> {
        reply(own::create(&self.pool, self.uid(&ctx)?, i).await)
    }

    #[tool(
        description = "Search foods by name: the user's own foods (`own`, use their id as own_food_id) and the reference table (`foods`, Anses Ciqual, French generic foods: code to use as food_id, name, group, kcal/protein/carbs/fat per 100 g, `incomplete` when Ciqual lacks a value, counted as 0). Use it before estimating the values of an ingredient."
    )]
    async fn search_foods(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<SearchFoods>,
    ) -> Result<CallToolResult, McpError> {
        let limit = a.limit.unwrap_or(10);
        reply(foods::search(&self.pool, self.uid(&ctx)?, &a.query, limit).await)
    }

    #[tool(
        description = "Change some fields of one of the user's own foods. Recipes are not affected: they keep the values they copied."
    )]
    async fn update_own_food(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<Update<own::OwnFoodPatch>>,
    ) -> Result<CallToolResult, McpError> {
        reply(own::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(
        description = "Delete one of the user's own foods. Recipes keep the values they copied."
    )]
    async fn delete_own_food(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            own::delete(&self.pool, self.uid(&ctx)?, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "List recipes with their lines (name, unit, quantity, values per unit, origin), steps, total and per-portion macros."
    )]
    async fn list_recipes(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::list(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Create a recipe: lines (a quantity each, values copied from a reference food or an own food, or typed), the number of portions it makes and its ordered steps (lines referred to by position)."
    )]
    async fn create_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(r): Parameters<recipes::NewRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::create(&self.pool, self.uid(&ctx)?, r).await)
    }

    #[tool(
        description = "Change some fields of a recipe; `items` and `steps` each replace the whole list (give the id of the lines to keep, with just their quantity to keep their values)."
    )]
    async fn update_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<UpdateRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(
        description = "Copy a recipe (lines, steps, remarks) to make a variant; then change the copy with update_recipe. Default name \"<name> (copie)\"."
    )]
    async fn duplicate_recipe(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(d): Parameters<recipes::DuplicateRecipe>,
    ) -> Result<CallToolResult, McpError> {
        reply(recipes::duplicate(&self.pool, self.uid(&ctx)?, d).await)
    }

    #[tool(
        description = "Import a complete recipe in one go: each ingredient copies its values from a reference food (food_id) or an own food (own_food_id), or gives estimated values; steps name the ingredients they use. All or nothing. dry_run returns the result without saving. The reply lists the estimated lines."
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
