//! Activities of a day.

use super::DayQuery;
use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use pantrium_core::activities;

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/activities", get(list_activities).post(create_one))
        .route(
            "/activities/{id}",
            get(get_one).patch(update_one).delete(delete_one),
        )
}

async fn list_activities(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<activities::Activity>> {
    Ok(Json(activities::list_day(&s.pool, user.id, q.day).await?))
}

super::entity_handlers!(
    activities,
    activities::Activity,
    activities::NewActivity,
    activities::ActivityPatch
);
