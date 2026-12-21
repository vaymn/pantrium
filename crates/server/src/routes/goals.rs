//! Goals and the onboarding questionnaire (profile).

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use pantrium_core::{clock, goals, profile};
use uuid::Uuid;

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/goals", get(get_goals).patch(update_goals))
        .route("/goals/adjustments", get(list_adjustments))
        .route("/goals/adjustments/{id}/undo", post(undo_adjustment))
        .route("/goals/adjustments/{id}/seen", post(seen_adjustment))
        .route("/profile", get(get_profile))
        .route("/profile/estimate", post(estimate_profile))
        .route("/profile/apply", post(apply_profile))
        .route("/profile/dismiss", post(dismiss_profile))
        .route("/profile/answers", axum::routing::put(save_answers))
}

async fn get_goals(State(s): State<AppState>, AuthUser(user): AuthUser) -> ApiResult<goals::Goals> {
    Ok(Json(goals::get(&s.pool, user.id).await?))
}
async fn update_goals(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(p): Json<goals::GoalsPatch>,
) -> ApiResult<goals::Goals> {
    Ok(Json(goals::update(&s.pool, user.id, p).await?))
}

/// Automatic adjustments (#194), newest first.
async fn list_adjustments(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<goals::auto::Adjustment>> {
    Ok(Json(goals::auto::list(&s.pool, user.id).await?))
}
/// Puts back the goals from before the latest adjustment.
async fn undo_adjustment(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<goals::Goals> {
    Ok(Json(
        goals::auto::undo(&s.pool, user.id, id, clock::today(s.tz)).await?,
    ))
}
async fn seen_adjustment(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<goals::auto::Adjustment> {
    Ok(Json(goals::auto::seen(&s.pool, user.id, id).await?))
}

async fn get_profile(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<profile::Profile> {
    Ok(Json(profile::get(&s.pool, user.id).await?))
}
/// Proposed goals for these answers; saves nothing.
async fn estimate_profile(
    State(s): State<AppState>,
    AuthUser(_): AuthUser,
    Json(a): Json<profile::Answers>,
) -> ApiResult<profile::Estimate> {
    Ok(Json(profile::estimate(&a, clock::today(s.tz))?))
}
async fn apply_profile(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(p): Json<profile::Apply>,
) -> ApiResult<goals::Goals> {
    Ok(Json(
        profile::apply(&s.pool, user.id, p, clock::today(s.tz)).await?,
    ))
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveAnswers {
    answers: profile::Answers,
}
async fn save_answers(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(b): Json<SaveAnswers>,
) -> ApiResult<profile::Profile> {
    Ok(Json(
        profile::save_answers(&s.pool, user.id, b.answers, clock::today(s.tz)).await?,
    ))
}
async fn dismiss_profile(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<profile::Profile> {
    Ok(Json(profile::dismiss(&s.pool, user.id).await?))
}
