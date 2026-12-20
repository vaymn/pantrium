//! Meals, activities and the day / history views.

use chrono::NaiveDate;
use pantrium_core::{activities, meals, summary};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router, ErrorData as McpError, RoleServer,
};
use serde::Deserialize;

use crate::{reply, IdArg, Pantrium, Update};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DayArg {
    /// YYYY-MM-DD; defaults to today.
    pub day: Option<NaiveDate>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeArg {
    /// First day, YYYY-MM-DD.
    pub from: NaiveDate,
    /// Last day (inclusive), YYYY-MM-DD; defaults to today.
    pub to: Option<NaiveDate>,
}

#[tool_router(router = journal_tools, vis = "pub(crate)")]
impl Pantrium {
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
        Parameters(u): Parameters<Update<meals::MealPatch>>,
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
        description = "Log an activity with the estimated extra kcal burned. Put the assumption in `note`. It raises the day's goal by half these kcal (capped at 400 a day), unless goals.sport_in_goal is true (sport already in the base goal): call day_summary for the new remaining kcal."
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
        Parameters(u): Parameters<Update<activities::ActivityPatch>>,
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
        description = "Summary of a day: intake totals; `base_goals` (before the activity bonus), `bonus` (zero when base_goals.sport_in_goal is true) and `goals` (the day's goals, bonus included); `remaining_kcal` (the value to tell the user); macro split, meals and activities with their ids; `goals_adjusted` when the goals were just adjusted automatically (tell the user, who can undo it in the app)."
    )]
    async fn day_summary(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(a): Parameters<DayArg>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            pantrium_core::goals::auto::day(
                &self.pool,
                self.uid(&ctx)?,
                a.day.unwrap_or_else(|| self.today()),
                self.today(),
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
                a.to.unwrap_or_else(|| self.today()),
            )
            .await,
        )
    }
}
