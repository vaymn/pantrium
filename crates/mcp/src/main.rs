use pantrium_mcp::Pantrium;
use rmcp::{transport::stdio, ServiceExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // stdout carries the MCP protocol: logs go to stderr.
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let user_name = std::env::var("PANTRIUM_DEFAULT_USER").unwrap_or_else(|_| "default".into());
    let tz = pantrium_core::clock::tz_from_env()?;
    let pool = pantrium_core::connect(&database_url).await?;
    let user = pantrium_core::users::ensure_user(&pool, &user_name).await?;

    let service = Pantrium::new(pool, Some(user), tz).serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
