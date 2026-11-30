//! Meals of a day.

use super::DayQuery;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use pantrium_core::meals;
use uuid::Uuid;

use crate::{ApiError, ApiResult, AppState, AuthUser, Created};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/meals", get(list_meals).post(create_meal))
        .route(
            "/meals/{id}",
            get(get_meal).patch(update_meal).delete(delete_meal),
        )
}

async fn list_meals(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<meals::Meal>> {
    Ok(Json(meals::list_day(&s.pool, user.id, q.day).await?))
}
async fn create_meal(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(m): Json<meals::NewMeal>,
) -> Result<Created<meals::Meal>, ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(meals::create(&s.pool, user.id, m).await?),
    ))
}
async fn get_meal(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<meals::Meal> {
    Ok(Json(meals::get(&s.pool, user.id, id).await?))
}
async fn update_meal(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<meals::MealPatch>,
) -> ApiResult<meals::Meal> {
    Ok(Json(meals::update(&s.pool, user.id, id, p).await?))
}
async fn delete_meal(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    meals::delete(&s.pool, user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
