//! Meals of a day.

use super::DayQuery;
use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use pantrium_core::meals;

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/meals", get(list_meals).post(create_one))
        .route(
            "/meals/{id}",
            get(get_one).patch(update_one).delete(delete_one),
        )
}

async fn list_meals(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<meals::Meal>> {
    Ok(Json(meals::list_day(&s.pool, user.id, q.day).await?))
}

super::entity_handlers!(meals, meals::Meal, meals::NewMeal, meals::MealPatch);
