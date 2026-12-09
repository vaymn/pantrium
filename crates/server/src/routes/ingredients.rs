//! Ingredients.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use pantrium_core::ingredients;
use uuid::Uuid;

use crate::{ApiResult, AppState, AuthUser};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/ingredients", get(list_ingredients).post(create_one))
        .route("/ingredients/from-food", post(create_from_food))
        .route(
            "/ingredients/{id}/refresh-from-food",
            post(refresh_from_food),
        )
        .route(
            "/ingredients/{id}",
            get(get_one).patch(update_one).delete(delete_one),
        )
}

async fn list_ingredients(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<ingredients::Ingredient>> {
    Ok(Json(ingredients::list(&s.pool, user.id).await?))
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

super::entity_handlers!(
    ingredients,
    ingredients::Ingredient,
    ingredients::NewIngredient,
    ingredients::IngredientPatch
);
