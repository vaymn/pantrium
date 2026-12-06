//! Ingredients.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use pantrium_core::ingredients;
use uuid::Uuid;

use crate::{ApiError, ApiResult, AppState, AuthUser, Created};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/ingredients",
            get(list_ingredients).post(create_ingredient),
        )
        .route("/ingredients/from-food", post(create_from_food))
        .route(
            "/ingredients/{id}/refresh-from-food",
            post(refresh_from_food),
        )
        .route(
            "/ingredients/{id}",
            get(get_ingredient)
                .patch(update_ingredient)
                .delete(delete_ingredient),
        )
}

async fn list_ingredients(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<ingredients::Ingredient>> {
    Ok(Json(ingredients::list(&s.pool, user.id).await?))
}
async fn create_ingredient(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(i): Json<ingredients::NewIngredient>,
) -> Result<Created<ingredients::Ingredient>, ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(ingredients::create(&s.pool, user.id, i).await?),
    ))
}
async fn get_ingredient(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<ingredients::Ingredient> {
    Ok(Json(ingredients::get(&s.pool, user.id, id).await?))
}
async fn update_ingredient(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<ingredients::IngredientPatch>,
) -> ApiResult<ingredients::Ingredient> {
    Ok(Json(ingredients::update(&s.pool, user.id, id, p).await?))
}
async fn delete_ingredient(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    ingredients::delete(&s.pool, user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn create_from_food(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(i): Json<ingredients::NewIngredientFromFood>,
) -> ApiResult<ingredients::Ingredient> {
    Ok(Json(
        ingredients::create_from_food(&s.pool, user.id, i).await?,
    ))
}
async fn refresh_from_food(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<ingredients::Ingredient> {
    Ok(Json(
        ingredients::refresh_from_food(&s.pool, user.id, id).await?,
    ))
}
