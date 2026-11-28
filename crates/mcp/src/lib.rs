//! MCP tools over `pantrium-core`. The agent does the nutrition/activity estimation itself
//! and records its assumption in `note`.

use chrono::NaiveDate;
use chrono_tz::Tz;
use pantrium_core::{activities, dishes, goals, meals, summary, Error};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router, ErrorData as McpError, ServerHandler,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

const INSTRUCTIONS: &str = "Pantrium: calorie and macro tracking. You estimate kcal/protein/carbs/fat \
for meals and the extra kcal burned by activities (lower end of the range, on top of a normal day), \
then log them. Always put your estimation assumption in `note` (e.g. 'portion ~350 g'). \
Days are YYYY-MM-DD in the user's time zone; when omitted, today is used. \
Updates take the entry id plus a `changes` object with only the fields to change; unknown fields are rejected. \
The daily goal grows with activity: half the burned kcal, capped at 400, mostly as carbs. \
Use day_summary to tell the user what is left for the day. \
Prepared dishes: when the user eats something they cooked in advance or make often, check list_dishes \
and use eat_dish (it logs the meal and counts the portion down) instead of log_meal. When they cook a batch, \
create it with create_dish (kind batch, the number of portions, macros for the whole batch with macros_for = total).";

#[derive(Clone)]
pub struct Pantrium {
    pool: PgPool,
    user: Uuid,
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

#[tool_router]
impl Pantrium {
    pub fn new(pool: PgPool, user: Uuid, tz: Tz) -> Self {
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
        Parameters(m): Parameters<meals::NewMeal>,
    ) -> Result<CallToolResult, McpError> {
        reply(meals::create(&self.pool, self.user, m).await)
    }

    #[tool(
        description = "Change some fields of a logged meal (only given fields change; empty note clears it)."
    )]
    async fn update_meal(
        &self,
        Parameters(u): Parameters<UpdateMeal>,
    ) -> Result<CallToolResult, McpError> {
        reply(meals::update(&self.pool, self.user, u.id, u.changes).await)
    }

    #[tool(description = "Delete a logged meal.")]
    async fn delete_meal(
        &self,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            meals::delete(&self.pool, self.user, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Log an activity with the estimated extra kcal burned. Put the assumption in `note`."
    )]
    async fn log_activity(
        &self,
        Parameters(a): Parameters<activities::NewActivity>,
    ) -> Result<CallToolResult, McpError> {
        reply(activities::create(&self.pool, self.user, a).await)
    }

    #[tool(description = "Change some fields of a logged activity (only given fields change).")]
    async fn update_activity(
        &self,
        Parameters(u): Parameters<UpdateActivity>,
    ) -> Result<CallToolResult, McpError> {
        reply(activities::update(&self.pool, self.user, u.id, u.changes).await)
    }

    #[tool(description = "Delete a logged activity.")]
    async fn delete_activity(
        &self,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            activities::delete(&self.pool, self.user, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Summary of a day: intake totals, goals adjusted by activity bonus, kcal remaining, macro split, meals and activities with their ids."
    )]
    async fn day_summary(
        &self,
        Parameters(a): Parameters<DayArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            summary::day(
                &self.pool,
                self.user,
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
        Parameters(a): Parameters<RangeArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            summary::range(
                &self.pool,
                self.user,
                a.from,
                a.to.unwrap_or_else(|| pantrium_core::clock::today(self.tz)),
            )
            .await,
        )
    }

    #[tool(
        description = "List prepared dishes: batches with portions left and recurring dishes, available first. Macros are per portion."
    )]
    async fn list_dishes(&self) -> Result<CallToolResult, McpError> {
        reply(dishes::list(&self.pool, self.user).await)
    }

    #[tool(
        description = "Create a dish. Batch: give `portions`; with macros_for = total the macros are for the whole batch and get divided. Recurring: no portions, macros per portion."
    )]
    async fn create_dish(
        &self,
        Parameters(d): Parameters<dishes::NewDish>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::create(&self.pool, self.user, d).await)
    }

    #[tool(
        description = "Add or remove portions from a batch's stock without logging a meal (e.g. portions given away or thrown out). Clamped between 0 and the total."
    )]
    async fn adjust_dish_stock(
        &self,
        Parameters(a): Parameters<AdjustStock>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::adjust_stock(&self.pool, self.user, a.id, a.delta).await)
    }

    #[tool(
        description = "Change some fields of a dish (macros per portion). To correct the stock prefer adjust_dish_stock; portions_left sets an absolute value."
    )]
    async fn update_dish(
        &self,
        Parameters(u): Parameters<UpdateDish>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::update(&self.pool, self.user, u.id, u.changes).await)
    }

    #[tool(description = "Delete a dish. Meals already logged from it are kept.")]
    async fn delete_dish(
        &self,
        Parameters(a): Parameters<IdArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            dishes::delete(&self.pool, self.user, a.id)
                .await
                .map(|_| "deleted"),
        )
    }

    #[tool(
        description = "Log portions of a dish as a meal (macros computed from the dish) and count them down from a batch. Deleting that meal later gives the portions back."
    )]
    async fn eat_dish(
        &self,
        Parameters(e): Parameters<dishes::EatDish>,
    ) -> Result<CallToolResult, McpError> {
        reply(dishes::eat(&self.pool, self.user, e).await)
    }

    #[tool(description = "Get the user's daily goals (kcal, protein, carbs, fat) and body weight.")]
    async fn get_goals(&self) -> Result<CallToolResult, McpError> {
        reply(goals::get(&self.pool, self.user).await)
    }

    #[tool(
        description = "Change the user's daily goals and/or body weight (only given fields change)."
    )]
    async fn set_goals(
        &self,
        Parameters(p): Parameters<goals::GoalsPatch>,
    ) -> Result<CallToolResult, McpError> {
        reply(goals::update(&self.pool, self.user, p).await)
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
