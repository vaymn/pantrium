//! Weigh-ins and body measurements.

use pantrium_core::{measurements, weights};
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

#[tool_router(router = body_tools, vis = "pub(crate)")]
impl Pantrium {
    #[tool(
        description = "Log a weigh-in in kg (day defaults to today; a second one the same day replaces it). The goals' body weight then follows the 7-day trend."
    )]
    async fn log_weight(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(w): Parameters<weights::NewWeight>,
    ) -> Result<CallToolResult, McpError> {
        reply(weights::log(&self.pool, self.uid(&ctx)?, w, self.today()).await)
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
        description = "Log body measurements given by the user: circumferences in cm and body fat in % (day defaults to today). Logging the same day again completes its entry: measurements not given are kept, one given replaces the old value, null clears it. Returns the day's whole entry. Circumferences never change the goals; body fat feeds the recomputed goals (`update` of get_expenditure_estimate), applied automatically only when goals.auto_adjust is on."
    )]
    async fn log_measurements(
        &self,
        ctx: RequestContext<RoleServer>,
        Parameters(m): Parameters<measurements::NewMeasurements>,
    ) -> Result<CallToolResult, McpError> {
        reply(measurements::log(&self.pool, self.uid(&ctx)?, m, self.today()).await)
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
}
