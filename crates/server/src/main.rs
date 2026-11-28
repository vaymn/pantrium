use axum::Router;
use pantrium_server::{router, AppState};
use tower_http::services::{ServeDir, ServeFile};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let bind = std::env::var("PANTRIUM_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let static_dir =
        std::env::var("PANTRIUM_STATIC_DIR").unwrap_or_else(|_| "frontend/dist".into());
    let user_name = std::env::var("PANTRIUM_DEFAULT_USER").unwrap_or_else(|_| "default".into());

    let pool = pantrium_core::connect(&database_url).await?;
    let user = pantrium_core::users::ensure_user(&pool, &user_name).await?;

    let spa =
        ServeDir::new(&static_dir).fallback(ServeFile::new(format!("{static_dir}/index.html")));
    let app = Router::new()
        .nest("/api", router(AppState { pool, user }))
        .fallback_service(spa)
        .layer(tower_http::trace::TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on {bind}");
    axum::serve(listener, app).await?;
    Ok(())
}
