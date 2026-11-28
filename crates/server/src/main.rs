use axum::{routing::get, Json, Router};
use tower_http::services::{ServeDir, ServeFile};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let bind = std::env::var("PANTRIUM_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let static_dir = std::env::var("PANTRIUM_STATIC_DIR").unwrap_or_else(|_| "frontend/dist".into());

    let pool = pantrium_core::connect(&database_url).await?;

    let api = Router::new().route("/health", get(|| async { Json(serde_json::json!({ "ok": true })) }));

    let spa = ServeDir::new(&static_dir).fallback(ServeFile::new(format!("{static_dir}/index.html")));
    let app = Router::new()
        .nest("/api", api)
        .fallback_service(spa)
        .with_state(pool)
        .layer(tower_http::trace::TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on {bind}");
    axum::serve(listener, app).await?;
    Ok(())
}
