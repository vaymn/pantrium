//! Recipes, duplicating them and cooking them into a dish.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use pantrium_core::{dishes, recipes};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiError, ApiResult, AppState, AuthUser, Created};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/recipes", get(list_recipes).post(create_one))
        .route(
            "/recipes/{id}",
            get(get_one).patch(update_one).delete(delete_one),
        )
        .route("/recipes/{id}/cook", post(cook_recipe))
        .route("/recipes/{id}/duplicate", post(duplicate_recipe))
        .route("/recipes/{id}/items/{item}/refresh", post(refresh_item))
}

async fn list_recipes(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<recipes::Recipe>> {
    Ok(Json(recipes::list(&s.pool, user.id).await?))
}

async fn refresh_item(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path((id, item)): Path<(Uuid, Uuid)>,
) -> ApiResult<recipes::Recipe> {
    Ok(Json(
        recipes::refresh_item(&s.pool, user.id, id, item).await?,
    ))
}

/// Body of `POST /recipes/{id}/duplicate`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DuplicateBody {
    name: Option<String>,
}

async fn duplicate_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    b: Option<Json<DuplicateBody>>,
) -> Result<Created<recipes::Recipe>, ApiError> {
    let d = recipes::DuplicateRecipe {
        recipe_id: id,
        name: b.and_then(|Json(b)| b.name),
    };
    Ok((
        StatusCode::CREATED,
        Json(recipes::duplicate(&s.pool, user.id, d).await?),
    ))
}

/// Body of `POST /recipes/{id}/cook` (the recipe id comes from the path).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CookBody {
    #[serde(default = "pantrium_core::model::one")]
    scale: f64,
    portions: Option<f64>,
}

async fn cook_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<CookBody>,
) -> Result<Created<dishes::Dish>, ApiError> {
    let c = recipes::CookRecipe {
        recipe_id: id,
        scale: b.scale,
        portions: b.portions,
    };
    Ok((
        StatusCode::CREATED,
        Json(recipes::cook(&s.pool, user.id, c).await?),
    ))
}

super::entity_handlers!(
    recipes,
    recipes::Recipe,
    recipes::NewRecipe,
    recipes::RecipePatch
);
