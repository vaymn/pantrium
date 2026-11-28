//! HTTP API under `/api`. Handlers are thin: all logic lives in `pantrium-core`.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::NaiveDate;
use pantrium_core::{activities, dishes, goals, meals, summary, Error};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    /// Acting user. Until auth lands (M3) this is the default user resolved at startup.
    pub user: Uuid,
}

pub struct ApiError(Error);

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self.0 {
            Error::NotFound => (StatusCode::NOT_FOUND, "not found".to_string()),
            Error::Validation(m) => (StatusCode::UNPROCESSABLE_ENTITY, m.clone()),
            Error::Db(e) => {
                tracing::error!("database error: {e}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal error".to_string(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route(
            "/health",
            get(|| async { Json(serde_json::json!({ "ok": true })) }),
        )
        .route("/meals", get(list_meals).post(create_meal))
        .route(
            "/meals/{id}",
            get(get_meal).patch(update_meal).delete(delete_meal),
        )
        .route("/activities", get(list_activities).post(create_activity))
        .route(
            "/activities/{id}",
            get(get_activity)
                .patch(update_activity)
                .delete(delete_activity),
        )
        .route("/goals", get(get_goals).patch(update_goals))
        .route("/dishes", get(list_dishes).post(create_dish))
        .route(
            "/dishes/{id}",
            get(get_dish).patch(update_dish).delete(delete_dish),
        )
        .route("/dishes/{id}/eat", post(eat_dish))
        .route("/dishes/{id}/stock", post(adjust_stock))
        .route("/days", get(days_range))
        .route("/days/{day}", get(day_summary))
        .with_state(state)
}

#[derive(Deserialize)]
struct DayQuery {
    day: NaiveDate,
}

#[derive(Deserialize)]
struct RangeQuery {
    from: NaiveDate,
    to: NaiveDate,
}

async fn list_meals(
    State(s): State<AppState>,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<meals::Meal>> {
    Ok(Json(meals::list_day(&s.pool, s.user, q.day).await?))
}
async fn create_meal(
    State(s): State<AppState>,
    Json(m): Json<meals::NewMeal>,
) -> Result<(StatusCode, Json<meals::Meal>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(meals::create(&s.pool, s.user, m).await?),
    ))
}
async fn get_meal(State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<meals::Meal> {
    Ok(Json(meals::get(&s.pool, s.user, id).await?))
}
async fn update_meal(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<meals::MealPatch>,
) -> ApiResult<meals::Meal> {
    Ok(Json(meals::update(&s.pool, s.user, id, p).await?))
}
async fn delete_meal(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    meals::delete(&s.pool, s.user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_activities(
    State(s): State<AppState>,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<activities::Activity>> {
    Ok(Json(activities::list_day(&s.pool, s.user, q.day).await?))
}
async fn create_activity(
    State(s): State<AppState>,
    Json(a): Json<activities::NewActivity>,
) -> Result<(StatusCode, Json<activities::Activity>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(activities::create(&s.pool, s.user, a).await?),
    ))
}
async fn get_activity(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<activities::Activity> {
    Ok(Json(activities::get(&s.pool, s.user, id).await?))
}
async fn update_activity(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<activities::ActivityPatch>,
) -> ApiResult<activities::Activity> {
    Ok(Json(activities::update(&s.pool, s.user, id, p).await?))
}
async fn delete_activity(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    activities::delete(&s.pool, s.user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_goals(State(s): State<AppState>) -> ApiResult<goals::Goals> {
    Ok(Json(goals::get(&s.pool, s.user).await?))
}
async fn update_goals(
    State(s): State<AppState>,
    Json(p): Json<goals::GoalsPatch>,
) -> ApiResult<goals::Goals> {
    Ok(Json(goals::update(&s.pool, s.user, p).await?))
}

async fn day_summary(
    State(s): State<AppState>,
    Path(day): Path<NaiveDate>,
) -> ApiResult<summary::DaySummary> {
    Ok(Json(summary::day(&s.pool, s.user, day).await?))
}
async fn days_range(
    State(s): State<AppState>,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Vec<summary::DayTotal>> {
    Ok(Json(summary::range(&s.pool, s.user, q.from, q.to).await?))
}

async fn list_dishes(State(s): State<AppState>) -> ApiResult<Vec<dishes::Dish>> {
    Ok(Json(dishes::list(&s.pool, s.user).await?))
}
async fn create_dish(
    State(s): State<AppState>,
    Json(d): Json<dishes::NewDish>,
) -> Result<(StatusCode, Json<dishes::Dish>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(dishes::create(&s.pool, s.user, d).await?),
    ))
}
async fn get_dish(State(s): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<dishes::Dish> {
    Ok(Json(dishes::get(&s.pool, s.user, id).await?))
}
async fn update_dish(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(p): Json<dishes::DishPatch>,
) -> ApiResult<dishes::Dish> {
    Ok(Json(dishes::update(&s.pool, s.user, id, p).await?))
}
async fn delete_dish(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    dishes::delete(&s.pool, s.user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Body of `POST /dishes/{id}/eat` (the dish id comes from the path).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EatBody {
    day: NaiveDate,
    slot: Option<pantrium_core::model::Slot>,
    #[serde(default = "one")]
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
    Path(id): Path<Uuid>,
    Json(b): Json<StockBody>,
) -> ApiResult<dishes::Dish> {
    Ok(Json(
        dishes::adjust_stock(&s.pool, s.user, id, b.delta).await?,
    ))
}

fn one() -> f64 {
    1.0
}

async fn eat_dish(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    Json(b): Json<EatBody>,
) -> Result<(StatusCode, Json<dishes::Eaten>), ApiError> {
    let e = dishes::EatDish {
        dish_id: id,
        day: b.day,
        slot: b.slot,
        portions: b.portions,
        note: b.note,
    };
    Ok((
        StatusCode::CREATED,
        Json(dishes::eat(&s.pool, s.user, e).await?),
    ))
}
