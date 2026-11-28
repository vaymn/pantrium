//! MCP server exposing Pantrium tools (log meal, log activity, day summary...).
//! TODO: pick an MCP SDK (e.g. `rmcp`) and wire tools to pantrium-core services.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")?;
    let _pool = pantrium_core::connect(&database_url).await?;
    eprintln!("pantrium-mcp: not implemented yet");
    Ok(())
}
