//! HTTP API under `/api` and remote MCP under `/mcp`. Handlers are thin: all logic lives in
//! `pantrium-core`. Every data route takes an [`AuthUser`], so nothing is reachable anonymously.

mod auth;
pub mod limit;

pub use auth::{AuthUser, SESSION_COOKIE};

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
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub tz: chrono_tz::Tz,
    /// Mark the session cookie `Secure` (true behind HTTPS).
    pub secure_cookie: bool,
    /// Hosts accepted by the MCP endpoint (DNS rebinding protection), e.g. the public domain.
    pub allowed_hosts: Vec<String>,
    pub login_limiter: std::sync::Arc<limit::LoginLimiter>,
}

pub enum ApiError {
    Core(Error),
    Unauthorized,
    TooManyAttempts(std::time::Duration),
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError::Core(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let e = match self {
            ApiError::TooManyAttempts(wait) => {
                let mut r = (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(serde_json::json!({ "error": format!("trop de tentatives, réessaie dans {} s", wait.as_secs().max(1)) })),
                )
                    .into_response();
                r.headers_mut().insert(
                    axum::http::header::RETRY_AFTER,
                    wait.as_secs().max(1).into(),
                );
                return r;
            }
            ApiError::Unauthorized => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({ "error": "not authenticated" })),
                )
                    .into_response();
            }
            ApiError::Core(e) => e,
        };
        let (status, msg) = match &e {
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

/// The whole application: `/api`, `/mcp` (bearer token) and, if given, the built SPA.
pub fn app(state: AppState, static_dir: Option<&str>) -> Router {
    let mcp = pantrium_mcp::http_service(state.pool.clone(), state.tz, state.allowed_hosts.clone());
    let mut app = Router::new()
        .nest("/api", router(state.clone()))
        .nest_service(
            "/mcp",
            Router::new()
                .fallback_service(mcp)
                .layer(axum::middleware::from_fn_with_state(state, auth::mcp_auth)),
        );
    if let Some(dir) = static_dir {
        app = app.fallback_service(
            ServeDir::new(dir).fallback(ServeFile::new(format!("{dir}/index.html"))),
        );
    }
    app
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/tokens", get(auth::list_tokens).post(auth::create_token))
        .route("/tokens/{id}", axum::routing::delete(auth::revoke_token))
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
    AuthUser(user): AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<meals::Meal>> {
    Ok(Json(meals::list_day(&s.pool, user.id, q.day).await?))
}
async fn create_meal(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(m): Json<meals::NewMeal>,
) -> Result<(StatusCode, Json<meals::Meal>), ApiError> {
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

async fn list_activities(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DayQuery>,
) -> ApiResult<Vec<activities::Activity>> {
    Ok(Json(activities::list_day(&s.pool, user.id, q.day).await?))
}
async fn create_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(a): Json<activities::NewActivity>,
) -> Result<(StatusCode, Json<activities::Activity>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(activities::create(&s.pool, user.id, a).await?),
    ))
}
async fn get_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<activities::Activity> {
    Ok(Json(activities::get(&s.pool, user.id, id).await?))
}
async fn update_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<activities::ActivityPatch>,
) -> ApiResult<activities::Activity> {
    Ok(Json(activities::update(&s.pool, user.id, id, p).await?))
}
async fn delete_activity(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    activities::delete(&s.pool, user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_goals(State(s): State<AppState>, AuthUser(user): AuthUser) -> ApiResult<goals::Goals> {
    Ok(Json(goals::get(&s.pool, user.id).await?))
}
async fn update_goals(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(p): Json<goals::GoalsPatch>,
) -> ApiResult<goals::Goals> {
    Ok(Json(goals::update(&s.pool, user.id, p).await?))
}

async fn day_summary(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(day): Path<NaiveDate>,
) -> ApiResult<summary::DaySummary> {
    Ok(Json(summary::day(&s.pool, user.id, day).await?))
}
async fn days_range(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Vec<summary::DayTotal>> {
    Ok(Json(summary::range(&s.pool, user.id, q.from, q.to).await?))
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
) -> Result<(StatusCode, Json<dishes::Dish>), ApiError> {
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
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<StockBody>,
) -> ApiResult<dishes::Dish> {
    Ok(Json(
        dishes::adjust_stock(&s.pool, user.id, id, b.delta).await?,
    ))
}

fn one() -> f64 {
    1.0
}

async fn eat_dish(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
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
        Json(dishes::eat(&s.pool, user.id, e).await?),
    ))
}
