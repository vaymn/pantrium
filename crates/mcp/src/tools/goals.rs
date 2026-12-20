//! Goals, the onboarding questionnaire, weigh-ins and body measurements.

use pantrium_core::{goals, measurements, profile, weights, Error};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router, ErrorData as McpError, RoleServer,
};
use serde::Deserialize;

use crate::{reply, Pantrium};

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
struct MeasurementRange {
    /// First day, YYYY-MM-DD; defaults to 90 days before `to`.
    #[serde(default)]
    from: Option<chrono::NaiveDate>,
    /// Last day (inclusive), YYYY-MM-DD; defaults to today.
    #[serde(default)]
    to: Option<chrono::NaiveDate>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MeasurementDay {
    /// Day of the measurements to delete, YYYY-MM-DD.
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

#[tool_router(router = goal_tools, vis = "pub(crate)")]
impl Pantrium {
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
            profile::estimate(&a, self.today())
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
        reply(profile::apply(&self.pool, self.uid(&ctx)?, p, self.today()).await)
    }

    #[tool(
        description = "Log a weigh-in in kg (day defaults to today; a second one the same day replaces it). The goals' body weight then follows the 7-day trend."
    )]
    async fn log_weight(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(w): Parameters<weights::NewWeight>,
    ) -> Result<CallToolResult, McpError> {
        reply(weights::log(&self.pool, self.uid(&ctx)?, self.today(), w).await)
    }

    #[tool(description = "List weigh-ins with their 7-day trend (default: the last 30 days).")]
    async fn list_weights(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(q): Parameters<WeightRange>,
    ) -> Result<CallToolResult, McpError> {
        let to = q.to.unwrap_or_else(|| self.today());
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
        description = "Log body measurements given by the user: circumferences in cm and body fat in % (day defaults to today). Logging the same day again completes its entry: measurements not given are kept, one given replaces the old value, null clears it. Returns the day's whole entry. Informative only: goals are unchanged."
    )]
    async fn log_measurements(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(m): Parameters<measurements::NewMeasurements>,
    ) -> Result<CallToolResult, McpError> {
        reply(measurements::log(&self.pool, self.uid(&ctx)?, self.today(), m).await)
    }

    #[tool(
        description = "List body measurement entries, oldest first (default: the last 90 days), and for each measurement its first and last value over the period with the change in cm."
    )]
    async fn list_measurements(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(q): Parameters<MeasurementRange>,
    ) -> Result<CallToolResult, McpError> {
        let to = q.to.unwrap_or_else(|| self.today());
        let from = q.from.unwrap_or(to - chrono::Duration::days(89));
        reply(
            measurements::list(&self.pool, self.uid(&ctx)?, from, to)
                .await
                .map(|entries| {
                    let changes = measurements::changes(&entries);
                    serde_json::json!({ "measurements": entries, "changes": changes })
                }),
        )
    }

    #[tool(description = "Delete the body measurements of a day.")]
    async fn delete_measurements(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(q): Parameters<MeasurementDay>,
    ) -> Result<CallToolResult, McpError> {
        reply(
            measurements::delete(&self.pool, self.uid(&ctx)?, q.day)
                .await
                .map(|()| serde_json::json!({ "deleted": q.day })),
        )
    }

    #[tool(
        description = "Expenditure observed over the last 28 days (average intake − weight trend × 7700) vs the questionnaire's estimate, what data is missing if not enough yet, a proposed personal adjustment with its goals (`proposal`), or else goals recomputed with the trends of weight and body fat (`update`, when the kcal goal moves by 50 or more). Saves nothing."
    )]
    async fn get_expenditure_estimate(
        &self,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        reply(goals::expenditure::load(&self.pool, self.uid(&ctx)?, self.today()).await)
    }

    #[tool(
        description = "Get the user's base daily goals (kcal, protein, carbs, fat), without the day's activity bonus (see day_summary), body weight and sport_in_goal."
    )]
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
