//! Domain model, business rules and data access shared by the HTTP API and the MCP server.
//! Every function takes the acting `user_id`: all data is scoped per user.

pub mod activities;
pub mod adjust;
pub mod admin;
pub mod auth;
pub mod clock;
mod db;
pub mod dishes;
pub mod error;
pub mod foods;
pub mod goals;
pub mod import;
pub mod meals;
pub mod measurements;
pub mod model;
pub mod own_foods;
pub mod profile;
pub mod recipes;
pub mod summary;
pub mod users;
pub mod weights;

pub use error::{Error, Result};

use sqlx::postgres::{PgPool, PgPoolOptions};

pub async fn connect(database_url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await?;
    MIGRATOR.run(&pool).await?;
    foods::sync(&pool).await?;
    Ok(pool)
}

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
