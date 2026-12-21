//! Goals, the onboarding questionnaire and the observed expenditure.

use pantrium_core::{goals, profile, Error};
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
