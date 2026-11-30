//! Dishes, eating from them and their stock.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use chrono::NaiveDate;
use pantrium_core::dishes;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiError, ApiResult, AppState, AuthUser, Created};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/dishes", get(list_dishes).post(create_dish))
        .route(
            "/dishes/{id}",
            get(get_dish).patch(update_dish).delete(delete_dish),
        )
        .route("/dishes/{id}/eat", post(eat_dish))
        .route("/dishes/{id}/stock", post(adjust_stock))
}

async fn list_dishes(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<Vec<dishes::Dish>> {
    Ok(Json(dishes::list(&s.pool, user.id).await?))
}
async fn create_dish(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(d): Json<dishes::NewDish>,
) -> Result<Created<dishes::Dish>, ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(dishes::create(&s.pool, user.id, d).await?),
    ))
}
async fn get_dish(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<dishes::Dish> {
    Ok(Json(dishes::get(&s.pool, user.id, id).await?))
}
async fn update_dish(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<dishes::DishPatch>,
) -> ApiResult<dishes::Dish> {
    Ok(Json(dishes::update(&s.pool, user.id, id, p).await?))
}
async fn delete_dish(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    dishes::delete(&s.pool, user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Body of `POST /dishes/{id}/eat` (the dish id comes from the path).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EatBody {
    day: NaiveDate,
    slot: Option<pantrium_core::model::Slot>,
    #[serde(default = "pantrium_core::model::one")]
    portions: f64,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StockBody {
    delta: f64,
}

/// Relative stock change (+/- portions), applied under the dish row lock.
async fn adjust_stock(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<StockBody>,
) -> ApiResult<dishes::Dish> {
    Ok(Json(
        dishes::adjust_stock(&s.pool, user.id, id, b.delta).await?,
    ))
}

async fn eat_dish(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<EatBody>,
) -> Result<Created<dishes::Eaten>, ApiError> {
    let e = dishes::EatDish {
        dish_id: id,
        day: b.day,
        slot: b.slot,
        portions: b.portions,
        note: b.note,
    };
    Ok((
        StatusCode::CREATED,
        Json(dishes::eat(&s.pool, user.id, e).await?),
    ))
}
