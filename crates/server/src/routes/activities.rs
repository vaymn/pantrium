//! Activities of a day.

use super::DayQuery;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use pantrium_core::activities;
use uuid::Uuid;

use crate::{ApiError, ApiResult, AppState, AuthUser, Created};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/activities", get(list_activities).post(create_activity))
        .route(
            "/activities/{id}",
            get(get_activity)
                .patch(update_activity)
                .delete(delete_activity),
        )
}

async fn list_activities(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<activities::Activity>> {
    Ok(Json(activities::list_day(&s.pool, user.id, q.day).await?))
}
async fn create_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(a): Json<activities::NewActivity>,
) -> Result<Created<activities::Activity>, ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(activities::create(&s.pool, user.id, a).await?),
    ))
}
async fn get_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<activities::Activity> {
    Ok(Json(activities::get(&s.pool, user.id, id).await?))
}
async fn update_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<activities::ActivityPatch>,
) -> ApiResult<activities::Activity> {
    Ok(Json(activities::update(&s.pool, user.id, id, p).await?))
}
async fn delete_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    activities::delete(&s.pool, user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
