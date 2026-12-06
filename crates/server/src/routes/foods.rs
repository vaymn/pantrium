//! Reference foods (Ciqual), shared by every user.

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use pantrium_core::foods;
use serde::{Deserialize, Serialize};

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route("/foods", get(search_foods))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
    limit: Option<i64>,
}

#[derive(Serialize)]
struct SearchResult {
    /// Attribution to show with the results ("Anses, Table Ciqual 2025"), null without data.
    source: Option<String>,
    foods: Vec<foods::Food>,
}

async fn search_foods(
    State(s): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<SearchQuery>,
) -> ApiResult<SearchResult> {
    Ok(Json(SearchResult {
        source: foods::source(&s.pool).await?,
        foods: foods::search(&s.pool, &q.q, q.limit.unwrap_or(20)).await?,
    }))
}
