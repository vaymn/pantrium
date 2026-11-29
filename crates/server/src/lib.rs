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
use pantrium_core::{
    activities, clock, dishes, goals, ingredients, meals, profile, recipes, summary, weights, Error,
};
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
    /// Behind a reverse proxy: take the client IP from `X-Forwarded-For`. Otherwise the header
    /// is ignored (anyone could forge it) and the TCP peer address is used.
    pub trust_proxy: bool,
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
/// Version of this build: `PANTRIUM_VERSION` at compile time (set by `deploy/build-release.sh`
/// from `git describe`, e.g. `0.9.0` or `0.9.0-3-gabc1234`), else the crate version. No leading `v`.
pub fn version() -> &'static str {
    let v = option_env!("PANTRIUM_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    v.strip_prefix('v').unwrap_or(v)
}

pub fn app(state: AppState, static_dir: Option<&str>) -> Router {
    let mcp = pantrium_mcp::http_service(state.pool.clone(), state.tz, state.allowed_hosts.clone());
    let mut app = Router::new()
        // Own fallback: an unknown API path is a JSON 404, never the SPA's index.
        .nest(
            "/api",
            router(state.clone())
                .fallback(|| async { ApiError::Core(Error::NotFound).into_response() }),
        )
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
            get(|| async { Json(serde_json::json!({ "ok": true, "version": version() })) }),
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
        .route("/profile", get(get_profile))
        .route("/profile/estimate", post(estimate_profile))
        .route("/profile/apply", post(apply_profile))
        .route("/profile/dismiss", post(dismiss_profile))
        .route("/dishes", get(list_dishes).post(create_dish))
        .route(
            "/dishes/{id}",
            get(get_dish).patch(update_dish).delete(delete_dish),
        )
        .route("/dishes/{id}/eat", post(eat_dish))
        .route("/dishes/{id}/stock", post(adjust_stock))
        .route(
            "/ingredients",
            get(list_ingredients).post(create_ingredient),
        )
        .route(
            "/ingredients/{id}",
            get(get_ingredient)
                .patch(update_ingredient)
                .delete(delete_ingredient),
        )
        .route("/recipes", get(list_recipes).post(create_recipe))
        .route(
            "/recipes/{id}",
            get(get_recipe).patch(update_recipe).delete(delete_recipe),
        )
        .route("/recipes/{id}/cook", post(cook_recipe))
        .route("/recipes/{id}/duplicate", post(duplicate_recipe))
        .route("/weights", get(list_weights).post(log_weight))
        .route("/weights/expenditure", get(expenditure))
        .route("/weights/{day}", axum::routing::delete(delete_weight))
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
async fn log_weight(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(w): Json<weights::NewWeight>,
) -> ApiResult<weights::Weight> {
    Ok(Json(
        weights::log(&s.pool, user.id, clock::today(s.tz), w).await?,
    ))
}
async fn list_weights(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Vec<weights::WeightPoint>> {
    Ok(Json(weights::list(&s.pool, user.id, q.from, q.to).await?))
}
async fn delete_weight(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(day): Path<NaiveDate>,
) -> Result<StatusCode, ApiError> {
    weights::delete(&s.pool, user.id, day).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn expenditure(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<weights::Expenditure> {
    Ok(Json(
        weights::expenditure(&s.pool, user.id, clock::today(s.tz)).await?,
    ))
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

async fn get_profile(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<profile::Profile> {
    Ok(Json(profile::get(&s.pool, user.id).await?))
}
/// Proposed goals for these answers; saves nothing.
async fn estimate_profile(
    State(s): State<AppState>,
    AuthUser(_): AuthUser,
    Json(a): Json<profile::Answers>,
) -> ApiResult<profile::Estimate> {
    Ok(Json(profile::estimate(&a, clock::today(s.tz))?))
}
async fn apply_profile(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Json(p): Json<profile::Apply>,
) -> ApiResult<goals::Goals> {
    Ok(Json(
        profile::apply(&s.pool, user.id, p, clock::today(s.tz)).await?,
    ))
}
async fn dismiss_profile(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
) -> ApiResult<profile::Profile> {
    Ok(Json(profile::dismiss(&s.pool, user.id).await?))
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
) -> Result<(StatusCode, Json<ingredients::Ingredient>), ApiError> {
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
) -> Result<(StatusCode, Json<recipes::Recipe>), ApiError> {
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
) -> Result<(StatusCode, Json<recipes::Recipe>), ApiError> {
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
    #[serde(default = "one")]
    scale: f64,
    portions: Option<f64>,
}

async fn cook_recipe(
    State(s): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<CookBody>,
) -> Result<(StatusCode, Json<dishes::Dish>), ApiError> {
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
