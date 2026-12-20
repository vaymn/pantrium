//! Domain model, business rules and data access shared by the HTTP API and the MCP server.
//! Every function takes the acting `user_id`: all data is scoped per user; the day "today", when
//! needed, comes last (from [`clock::today`]).
//!
//! # Map
//! - base: [`error`], [`clock`], [`model`] (shared types and checks, partial patches), `db`;
//! - accounts: [`auth`], [`admin`], [`users`];
//! - journal: [`meals`], [`activities`], and [`summary`] (the day view, per-day totals);
//! - kitchen: [`dishes`], [`recipes`] (with `import`), [`foods`] (Ciqual and the user's own);
//! - body: [`weights`] (weigh-ins and their trend), [`measurements`];
//! - goals: [`goals`] decides them (bonus, questionnaire result, observed expenditure, goals
//!   recomputed from the trends, automatic adjustments), from the answers of [`profile`].
//!
//! # Dependencies
//! Three kinds of functions:
//! - **storage**, one table family each, which reads only its own tables, except in documented
//!   transactional composites: eating a dish logs a meal, deleting a dish meal gives the portions
//!   back, cooking a recipe creates a dish, recipe lines copy a food;
//! - **pure rules**, no database (`goals::bonus`, `profile::estimate`, `weights::trend`,
//!   `goals::expenditure::observe`, `goals::recompute`), unit-tested next to them;
//! - **use cases**, which compose them: `goals::update`, `profile::{apply, save_answers}`,
//!   `goals::expenditure::load`, `goals::auto`, `summary::{day, range}`.
//!
//! The goals row is everyone's business, so its SQL lives in one place, `goals::store`, called
//! by: `goals` itself, `profile` (answers and goals saved together), `weights` (the trend weight,
//! in the weigh-in's transaction), `auth::signup` and `users::ensure_user` (the row of a new
//! account). Deciding the goals stays in `goals`. Calls that go back up: `summary::day` runs
//! `goals::auto` (which reads `summary::range` and the profile), and `weights::log` /
//! `measurements::log` call `goals::auto::after_write` once their write is committed.

pub mod activities;
pub mod admin;
pub mod auth;
pub mod clock;
mod db;
pub mod dishes;
pub mod error;
pub mod foods;
pub mod goals;
pub mod meals;
pub mod measurements;
pub mod model;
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
    foods::ciqual::sync(&pool).await?;
    Ok(pool)
}

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");
