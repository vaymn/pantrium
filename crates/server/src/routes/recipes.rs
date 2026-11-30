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
        .route("/recipes", get(list_recipes).post(create_recipe))
        .route(
            "/recipes/{id}",
            get(get_recipe).patch(update_recipe).delete(delete_recipe),
        )
        .route("/recipes/{id}/cook", post(cook_recipe))
        .route("/recipes/{id}/duplicate", post(duplicate_recipe))
}

async fn list_recipes(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<recipes::Recipe>> {
    Ok(Json(recipes::list(&s.pool, user.id).await?))
}
async fn create_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(r): Json<recipes::NewRecipe>,
) -> Result<Created<recipes::Recipe>, ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(recipes::create(&s.pool, user.id, r).await?),
    ))
}
async fn get_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<recipes::Recipe> {
    Ok(Json(recipes::get(&s.pool, user.id, id).await?))
}
async fn update_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<recipes::RecipePatch>,
) -> ApiResult<recipes::Recipe> {
    Ok(Json(recipes::update(&s.pool, user.id, id, p).await?))
}
async fn delete_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    recipes::delete(&s.pool, user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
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
