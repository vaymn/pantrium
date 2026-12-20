//! Day summary and per-day totals over a range.

use super::RangeQuery;
use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use chrono::NaiveDate;
use pantrium_core::{clock, goals, summary};

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/days", get(days_range))
        .route("/days/{day}", get(day_summary))
}

async fn day_summary(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(day): Path<NaiveDate>,
) -> ApiResult<summary::DaySummary> {
    Ok(Json(
        goals::auto::day(&s.pool, user.id, day, clock::today(s.tz)).await?,
    ))
}
async fn days_range(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Vec<summary::DayTotal>> {
    Ok(Json(summary::range(&s.pool, user.id, q.from, q.to).await?))
}
