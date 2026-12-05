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
    // The login address of the user this local server acts as (created if needed).
    let email = std::env::var("PANTRIUM_DEFAULT_USER").map_err(|_| {
        anyhow::anyhow!("PANTRIUM_DEFAULT_USER must be set to a login e-mail address")
    })?;
    let email = pantrium_core::auth::normalize_email(&email)?;
    let tz = pantrium_core::clock::tz_from_env()?;
    let pool = pantrium_core::connect(&database_url).await?;
    let user = pantrium_core::users::ensure_user(&pool, &email).await?;

    let service = Pantrium::new(pool, Some(user), tz).serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
