//! `/api` handlers, one module per entity. Each exposes `routes()`; [`crate::router`] merges them.

use chrono::NaiveDate;
use serde::Deserialize;

/// The four standard handlers of an entity whose `pantrium_core` module has `create(pool, user,
/// new)`, `get(pool, user, id)`, `update(pool, user, id, patch)` and `delete(pool, user, id)`:
/// defines `create_one` (201), `get_one`, `update_one` and `delete_one` (204) in the calling
/// module. Other routes of the entity stay hand-written next to them.
macro_rules! entity_handlers {
    ($m:ident, $item:ty, $new:ty, $patch:ty) => {
        async fn create_one(
            axum::extract::State(s): axum::extract::State<$crate::AppState>,
            $crate::AuthUser(user): $crate::AuthUser,
            axum::Json(new): axum::Json<$new>,
        ) -> Result<$crate::Created<$item>, $crate::ApiError> {
            Ok((
                axum::http::StatusCode::CREATED,
                axum::Json($m::create(&s.pool, user.id, new).await?),
            ))
        }
        async fn get_one(
            axum::extract::State(s): axum::extract::State<$crate::AppState>,
            $crate::AuthUser(user): $crate::AuthUser,
            axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
        ) -> $crate::ApiResult<$item> {
            Ok(axum::Json($m::get(&s.pool, user.id, id).await?))
        }
        async fn update_one(
            axum::extract::State(s): axum::extract::State<$crate::AppState>,
            $crate::AuthUser(user): $crate::AuthUser,
            axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
            axum::Json(p): axum::Json<$patch>,
        ) -> $crate::ApiResult<$item> {
            Ok(axum::Json($m::update(&s.pool, user.id, id, p).await?))
        }
        async fn delete_one(
            axum::extract::State(s): axum::extract::State<$crate::AppState>,
            $crate::AuthUser(user): $crate::AuthUser,
            axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
        ) -> Result<axum::http::StatusCode, $crate::ApiError> {
            $m::delete(&s.pool, user.id, id).await?;
            Ok(axum::http::StatusCode::NO_CONTENT)
        }
    };
}
pub(crate) use entity_handlers;

pub(crate) mod activities;
pub(crate) mod admin;
pub(crate) mod auth;
pub(crate) mod days;
pub(crate) mod dishes;
pub(crate) mod foods;
pub(crate) mod goals;
pub(crate) mod meals;
pub(crate) mod measurements;
pub(crate) mod own_foods;
pub(crate) mod recipes;
pub(crate) mod weights;

#[derive(Deserialize)]
pub(crate) struct DayQuery {
    pub day: NaiveDate,
}

#[derive(Deserialize)]
pub(crate) struct RangeQuery {
    pub from: NaiveDate,
    pub to: NaiveDate,
}
