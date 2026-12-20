//! Body measurements (#186).

use super::RangeQuery;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get},
    Json, Router,
};
use chrono::NaiveDate;
use pantrium_core::{clock, measurements};

use crate::{ApiError, ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/measurements", get(list).post(log))
        .route("/measurements/{day}", delete(remove))
}

async fn log(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(m): Json<measurements::NewMeasurements>,
) -> ApiResult<measurements::Measurement> {
    Ok(Json(
        measurements::log(&s.pool, user.id, m, clock::today(s.tz)).await?,
    ))
}
async fn list(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Vec<measurements::Measurement>> {
    Ok(Json(
        measurements::list(&s.pool, user.id, q.from, q.to).await?,
    ))
}
async fn remove(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(day): Path<NaiveDate>,
) -> Result<StatusCode, ApiError> {
    measurements::delete(&s.pool, user.id, day).await?;
    Ok(StatusCode::NO_CONTENT)
}
