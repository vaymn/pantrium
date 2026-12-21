//! MCP tools over `pantrium-core`. The agent does the nutrition/activity estimation itself
//! and records its assumption in `note`.

use chrono::NaiveDate;
use chrono_tz::Tz;
use pantrium_core::Error;
use rmcp::{
    handler::server::router::tool::ToolRouter,
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool_handler,
    transport::streamable_http_server::{
        session::never::NeverSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    },
    ErrorData as McpError, RoleServer, ServerHandler,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

mod tools;

/// Server instructions sent to the agent (estimation conventions, which tool when).
const INSTRUCTIONS: &str = include_str!("instructions.md");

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
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdArg {
    pub id: Uuid,
}

/// Parameters of the `update_*` tools: the row and its partial patch.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Update<P> {
    pub id: Uuid,
    /// Only the fields to change.
    pub changes: P,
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
        Err(Error::Validation(m) | Error::Conflict(m)) => {
            Ok(CallToolResult::error(vec![ContentBlock::text(m)]))
        }
        Err(Error::Internal(m)) => {
            tracing::error!("internal error: {m}");
            Err(McpError::internal_error("internal error", None))
        }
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

impl Pantrium {
    pub fn new(pool: PgPool, user: Option<Uuid>, tz: Tz) -> Self {
        Self { pool, user, tz }
    }

    /// Every tool, used by `#[tool_handler]`.
    fn tool_router() -> ToolRouter<Self> {
        Self::journal_tools()
            + Self::dish_tools()
            + Self::recipe_tools()
            + Self::goal_tools()
            + Self::body_tools()
    }

    /// Today in the user's time zone, the default day of the tools.
    fn today(&self) -> NaiveDate {
        pantrium_core::clock::today(self.tz)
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
