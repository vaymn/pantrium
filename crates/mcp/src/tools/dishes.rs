//! Prepared dishes: batches, recurring dishes, eating from them.

use pantrium_core::dishes;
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

#[tool_router(router = dish_tools, vis = "pub(crate)")]
impl Pantrium {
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
}
