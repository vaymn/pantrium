//! Food search: the user's own foods and the reference foods (Ciqual), shared by every user.

use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use pantrium_core::{foods, own_foods};
use serde::{Deserialize, Serialize};

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/foods", get(search_foods))
        .route("/foods/{id}", get(get_food))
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
    /// The user's own foods matching.
    own: Vec<own_foods::OwnFood>,
    foods: Vec<foods::Food>,
}

async fn search_foods(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<SearchQuery>,
) -> ApiResult<SearchResult> {
    let limit = q.limit.unwrap_or(20);
    Ok(Json(SearchResult {
        source: foods::source(&s.pool).await?,
        own: own_foods::search(&s.pool, user.id, &q.q, limit.clamp(1, 50) as usize).await?,
        foods: foods::search(&s.pool, &q.q, limit).await?,
    }))
}

/// One reference food, to compute a recipe line's values again (per 100 g or per piece).
async fn get_food(
    State(s): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<i32>,
) -> ApiResult<foods::Food> {
    Ok(Json(foods::get(&s.pool, id).await?))
}
