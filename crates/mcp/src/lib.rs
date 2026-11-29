//! MCP tools over `pantrium-core`. The agent does the nutrition/activity estimation itself
//! and records its assumption in `note`.

use chrono::NaiveDate;
use chrono_tz::Tz;
use pantrium_core::{
    activities, dishes, goals, import, ingredients, meals, profile, recipes, summary, weights,
    Error,
};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        session::never::NeverSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    },
    ErrorData as McpError, RoleServer, ServerHandler,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WeightRange {
    /// First day, YYYY-MM-DD; defaults to 30 days before `to`.
    #[serde(default)]
    from: Option<chrono::NaiveDate>,
    /// Last day (inclusive), YYYY-MM-DD; defaults to today.
    #[serde(default)]
    to: Option<chrono::NaiveDate>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WeightDay {
    /// Day of the weigh-in to delete, YYYY-MM-DD.
    day: chrono::NaiveDate,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EstimateGoals {
    /// Answers to use instead of the saved ones.
    #[serde(default)]
    answers: Option<profile::Answers>,
    /// Current body weight in kg, replacing the saved one (e.g. after a weigh-in).
    #[serde(default)]
    weight_kg: Option<f64>,
}

const INSTRUCTIONS: &str = "Pantrium: calorie and macro tracking. You estimate kcal/protein/carbs/fat \
for meals and the extra kcal burned by activities (lower end of the range, on top of a normal day), \
then log them. Always put your estimation assumption in `note` (e.g. 'portion ~350 g'). \
Days are YYYY-MM-DD in the user's time zone; when omitted, today is used. \
Updates take the entry id plus a `changes` object with only the fields to change; unknown fields are rejected. \
The daily goal grows with activity: half the burned kcal, capped at 400, mostly as carbs \
(unless goals.sport_in_goal: the user's usual sport is then already in the goal and logged activities add nothing). \
Goals come from an onboarding questionnaire (get_profile): estimate_goals recomputes a proposal (e.g. when the weight \
changed); show it to the user and only once they explicitly agree save it with apply_goals (answers + goals, keeps the \
sport/bonus setting consistent; prefer it to set_goals for a proposal). Never change goals on your own. \
Weigh-ins: log_weight when the user gives their weight (one per day, the last replaces it); the goals' weight follows \
the 7-day trend. get_expenditure_estimate compares the expenditure observed from weight change and logged meals \
(after 14 days) with the questionnaire's estimate and may propose a new personal adjustment: explain it, and apply it \
(apply_goals with the proposal's `answers` and the kcal/macros of its `estimate`) only if the user agrees. \
Use day_summary to tell the user what is left for the day. \
Prepared dishes: when the user eats something they cooked in advance or make often, check list_dishes \
and use eat_dish (it logs the meal and counts the portion down) instead of log_meal. When they cook a batch, \
create it with create_dish (kind batch, the number of portions, macros for the whole batch with macros_for = total). \
Recipes: an ingredient is counted by weight (unit g: macros per 100 g, quantities in grams) or by piece (unit piece: \
eggs, onions, garlic cloves…, macros per piece, quantities in pieces); check list_ingredients before creating one, \
names are unique. A recipe lists ingredients with a quantity in their unit (a whole number of grams or of pieces) \
and its macros are computed; its method \
goes in `steps` (one instruction per step, in order; a step may be `{ text, items }` listing the recipe ingredients it \
uses, with a quantity only when an ingredient is split over several steps) and `description` holds remarks only \
(tips, storage, variants). To add a recipe found elsewhere (a text, a web page), use import_recipe: count what is \
counted (unit piece), weigh the rest in grams (spoons and cups through a density), use the unit an existing ingredient \
already has, give cautious macros for ingredients the user does not have yet and say they are estimates, keep the \
user's ingredient names (matching ignores case and accents); its steps name ingredients as \
`{ text, ingredients: [{ name, quantity? }] }`; \
use dry_run first when the user wants to check, then tell them which ingredients were created and which were reused. \
When the user cooks a recipe, use cook_recipe \
(it creates the batch dish) rather than create_dish.";

/// Authenticated user of an HTTP request. The HTTP layer validates the bearer token and puts
/// this into the request extensions; tools read it through the request context.
#[derive(Clone, Copy, Debug)]
pub struct McpUser(pub Uuid);

#[derive(Clone)]
pub struct Pantrium {
    pool: PgPool,
    /// Fixed user for the local stdio transport; `None` over HTTP, where each request
    /// carries its own [`McpUser`].
    user: Option<Uuid>,
    tz: Tz,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DayArg {
    /// YYYY-MM-DD; defaults to today.
    pub day: Option<NaiveDate>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdArg {
    pub id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeArg {
    /// First day, YYYY-MM-DD.
    pub from: NaiveDate,
    /// Last day (inclusive), YYYY-MM-DD; defaults to today.
    pub to: Option<NaiveDate>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMeal {
    pub id: Uuid,
    /// Only the fields to change.
    pub changes: meals::MealPatch,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdjustStock {
    pub id: Uuid,
    /// Portions to add to the stock (negative to remove), in steps of 0.5.
    pub delta: f64,
}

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
pub struct UpdateDish {
    pub id: Uuid,
    /// Only the fields to change.
    pub changes: dishes::DishPatch,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateActivity {
    pub id: Uuid,
    /// Only the fields to change.
    pub changes: activities::ActivityPatch,
}

/// Domain errors become tool errors the agent can read and fix; DB errors are internal.
fn reply<T: Serialize>(r: pantrium_core::Result<T>) -> Result<CallToolResult, McpError> {
    match r {
        Ok(v) => {
            let text = serde_json::to_string_pretty(&v)
                .map_err(|e| McpError::internal_error(e.to_string(), None))?;
            Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
        }
        Err(Error::NotFound) => Ok(CallToolResult::error(vec![ContentBlock::text("not found")])),
        Err(Error::Validation(m)) => Ok(CallToolResult::error(vec![ContentBlock::text(m)])),
        Err(Error::Db(e)) => {
            tracing::error!("database error: {e}");
            Err(McpError::internal_error("database error", None))
        }
    }
}

impl Pantrium {
    fn uid(&self, ctx: &RequestContext<RoleServer>) -> Result<Uuid, McpError> {
        ctx.extensions
            .get::<http::request::Parts>()
            .and_then(|p| p.extensions.get::<McpUser>())
            .map(|u| u.0)
            .or(self.user)
            .ok_or_else(|| McpError::invalid_request("not authenticated", None))
    }
}

/// Stateless Streamable HTTP service. Mount it behind a layer that authenticates the bearer
/// token and inserts [`McpUser`] into the request extensions.
pub fn http_service(
    pool: PgPool,
    tz: Tz,
    allowed_hosts: Vec<String>,
) -> StreamableHttpService<Pantrium, NeverSessionManager> {
    let mut config = StreamableHttpServerConfig::default().with_allowed_hosts(allowed_hosts);
    config.legacy_session_mode = false;
    config.json_response = true;
    StreamableHttpService::new(
        move || Ok(Pantrium::new(pool.clone(), None, tz)),
        Default::default(),
        config,
    )
}

#[tool_router]
impl Pantrium {
    pub fn new(pool: PgPool, user: Option<Uuid>, tz: Tz) -> Self {
        Self {
            pool,
            user,
            tz,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Log a meal with its estimated macros. Put the portion/estimation assumption in `note`."
    )]
    async fn log_meal(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(m): Parameters<meals::NewMeal>,
    ) -> Result<CallToolResult, McpError> {
        reply(meals::create(&self.pool, self.uid(&ctx)?, m).await)
    }

    #[tool(
        description = "Change some fields of a logged meal (only given fields change; empty note clears it)."
    )]
    async fn update_meal(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<UpdateMeal>,
    ) -> Result<CallToolResult, McpError> {
        reply(meals::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(description = "Delete a logged meal.")]
    async fn delete_meal(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            meals::delete(&self.pool, self.uid(&ctx)?, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Log an activity with the estimated extra kcal burned. Put the assumption in `note`."
    )]
    async fn log_activity(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<activities::NewActivity>,
    ) -> Result<CallToolResult, McpError> {
        reply(activities::create(&self.pool, self.uid(&ctx)?, a).await)
    }

    #[tool(description = "Change some fields of a logged activity (only given fields change).")]
    async fn update_activity(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<UpdateActivity>,
    ) -> Result<CallToolResult, McpError> {
        reply(activities::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(description = "Delete a logged activity.")]
    async fn delete_activity(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            activities::delete(&self.pool, self.uid(&ctx)?, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Summary of a day: intake totals, goals adjusted by activity bonus, kcal remaining, macro split, meals and activities with their ids."
    )]
    async fn day_summary(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<DayArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            summary::day(
                &self.pool,
                self.uid(&ctx)?,
                a.day
                    .unwrap_or_else(|| pantrium_core::clock::today(self.tz)),
            )
            .await,
        )
    }

    #[tool(
        description = "Per-day totals (intake, burned, adjusted kcal goal) over a date range, max one year."
    )]
    async fn history(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<RangeArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            summary::range(
                &self.pool,
                self.uid(&ctx)?,
                a.from,
                a.to.unwrap_or_else(|| pantrium_core::clock::today(self.tz)),
            )
            .await,
        )
    }

    #[tool(
        description = "List prepared dishes: batches with portions left and recurring dishes, available first. Macros are per portion."
    )]
    async fn list_dishes(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::list(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Create a dish. Batch: give `portions`; with macros_for = total the macros are for the whole batch and get divided. Recurring: no portions, macros per portion."
    )]
    async fn create_dish(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(d): Parameters<dishes::NewDish>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::create(&self.pool, self.uid(&ctx)?, d).await)
    }

    #[tool(
        description = "Add or remove portions from a batch's stock without logging a meal (e.g. portions given away or thrown out). Clamped between 0 and the total."
    )]
    async fn adjust_dish_stock(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<AdjustStock>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::adjust_stock(&self.pool, self.uid(&ctx)?, a.id, a.delta).await)
    }

    #[tool(
        description = "Change some fields of a dish (macros per portion). To correct the stock prefer adjust_dish_stock; portions_left sets an absolute value."
    )]
    async fn update_dish(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(u): Parameters<UpdateDish>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::update(&self.pool, self.uid(&ctx)?, u.id, u.changes).await)
    }

    #[tool(description = "Delete a dish. Meals already logged from it are kept.")]
    async fn delete_dish(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            dishes::delete(&self.pool, self.uid(&ctx)?, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Log portions of a dish as a meal (macros computed from the dish) and count them down from a batch. Deleting that meal later gives the portions back."
    )]
    async fn eat_dish(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(e): Parameters<dishes::EatDish>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::eat(&self.pool, self.uid(&ctx)?, e).await)
    }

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

    #[tool(
        description = "Get the user's onboarding answers (sex, birth year, height, weight, body shape, work, sport, aim, pace, personal adjustment), or null if never answered."
    )]
    async fn get_profile(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(profile::get(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Propose daily goals from onboarding answers, with every step (resting expenditure, activity level, sport, adjustment, aim, macros) and warnings. Saves nothing: without `answers`, uses the saved ones, optionally with a new `weight_kg`. Show the proposal and let the user decide; change goals only with their explicit agreement."
    )]
    async fn estimate_goals(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(p): Parameters<EstimateGoals>,
    ) -> Result<CallToolResult, McpError> {
        let uid = self.uid(&ctx)?;
        let res = async {
            let mut a = match p.answers {
                Some(a) => a,
                None => profile::get(&self.pool, uid)
                    .await?
                    .answers
                    .ok_or_else(|| {
                        Error::Validation(
                            "no saved answers: the user has not filled in the questionnaire yet"
                                .into(),
                        )
                    })?,
            };
            if let Some(w) = p.weight_kg {
                a.weight_kg = w;
            }
            profile::estimate(&a, pantrium_core::clock::today(self.tz))
        }
        .await;
        reply(res)
    }

    #[tool(
        description = "Save onboarding answers and the goals the user accepted (from estimate_goals, possibly edited), in one go: this also sets the weight and whether usual sport is in the goal (which turns the activity bonus off). Only with the user's explicit agreement."
    )]
    async fn apply_goals(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(p): Parameters<profile::Apply>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            profile::apply(
                &self.pool,
                self.uid(&ctx)?,
                p,
                pantrium_core::clock::today(self.tz),
            )
            .await,
        )
    }

    #[tool(
        description = "Log a weigh-in in kg (day defaults to today; a second one the same day replaces it). The goals' body weight then follows the 7-day trend."
    )]
    async fn log_weight(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(w): Parameters<weights::NewWeight>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            weights::log(
                &self.pool,
                self.uid(&ctx)?,
                pantrium_core::clock::today(self.tz),
                w,
            )
            .await,
        )
    }

    #[tool(description = "List weigh-ins with their 7-day trend (default: the last 30 days).")]
    async fn list_weights(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(q): Parameters<WeightRange>,
    ) -> Result<CallToolResult, McpError> {
        let to = q.to.unwrap_or_else(|| pantrium_core::clock::today(self.tz));
        let from = q.from.unwrap_or(to - chrono::Duration::days(29));
        reply(weights::list(&self.pool, self.uid(&ctx)?, from, to).await)
    }

    #[tool(description = "Delete the weigh-in of a day.")]
    async fn delete_weight(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(q): Parameters<WeightDay>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            weights::delete(&self.pool, self.uid(&ctx)?, q.day)
                .await
                .map(|()| serde_json::json!({ "deleted": q.day })),
        )
    }

    #[tool(
        description = "Expenditure observed over the last 28 days (average intake − weight trend × 7700) vs the questionnaire's estimate, what data is missing if not enough yet, whether to redo the questionnaire (weight moved 2 kg), and a proposed personal adjustment with its goals. Saves nothing."
    )]
    async fn get_expenditure_estimate(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            weights::expenditure(
                &self.pool,
                self.uid(&ctx)?,
                pantrium_core::clock::today(self.tz),
            )
            .await,
        )
    }

    #[tool(description = "Get the user's daily goals (kcal, protein, carbs, fat) and body weight.")]
    async fn get_goals(&self, ctx: RequestContext<RoleServer>) -> Result<CallToolResult, McpError> {
        reply(goals::get(&self.pool, self.uid(&ctx)?).await)
    }

    #[tool(
        description = "Change the user's daily goals and/or body weight (only given fields change)."
    )]
    async fn set_goals(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(p): Parameters<goals::GoalsPatch>,
    ) -> Result<CallToolResult, McpError> {
        reply(goals::update(&self.pool, self.uid(&ctx)?, p).await)
    }
}

#[tool_handler]
impl ServerHandler for Pantrium {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new(
                "pantrium",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(INSTRUCTIONS)
    }
}
