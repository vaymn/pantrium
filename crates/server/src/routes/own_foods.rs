//! The user's own foods (a catalogue of foods the reference table lacks).

use axum::{extract::State, routing::get, Json, Router};
use pantrium_core::own_foods;

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/foods/mine", get(list_own_foods).post(create_one))
        .route(
            "/foods/mine/{id}",
            get(get_one).patch(update_one).delete(delete_one),
        )
}

async fn list_own_foods(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<own_foods::OwnFood>> {
    Ok(Json(own_foods::list(&s.pool, user.id).await?))
}

super::entity_handlers!(
    own_foods,
    own_foods::OwnFood,
    own_foods::NewOwnFood,
    own_foods::OwnFoodPatch
);
