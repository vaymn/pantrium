//! Weigh-ins and the observed expenditure.

use super::RangeQuery;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get},
    Json, Router,
};
use chrono::NaiveDate;
use pantrium_core::{clock, goals, weights};

use crate::{ApiError, ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/weights", get(list_weights).post(log_weight))
        .route("/weights/expenditure", get(expenditure))
        .route("/weights/{day}", delete(delete_weight))
}

async fn log_weight(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(w): Json<weights::NewWeight>,
) -> ApiResult<weights::Weight> {
    Ok(Json(
        weights::log(&s.pool, user.id, clock::today(s.tz), w).await?,
    ))
}
async fn list_weights(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Vec<weights::WeightPoint>> {
    Ok(Json(weights::list(&s.pool, user.id, q.from, q.to).await?))
}
async fn delete_weight(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(day): Path<NaiveDate>,
) -> Result<StatusCode, ApiError> {
    weights::delete(&s.pool, user.id, day).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn expenditure(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<goals::expenditure::Expenditure> {
    Ok(Json(
        goals::expenditure::load(&s.pool, user.id, clock::today(s.tz)).await?,
    ))
}
