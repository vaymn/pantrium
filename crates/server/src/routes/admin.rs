//! Account administration (#144): admins only, from a browser session. Nothing here returns a
//! user's data: only `admin::Account` fields, and a temporary password once.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use pantrium_core::admin::{self, Account};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AdminUser, ApiError, ApiResult, AppState};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/users", get(list))
        .route("/admin/users/{id}", axum::routing::delete(delete))
        .route("/admin/users/{id}/reset-password", post(reset_password))
        .route("/admin/users/{id}/disable", post(disable))
        .route("/admin/users/{id}/enable", post(enable))
        .route("/admin/users/{id}/anonymize", post(anonymize))
}

async fn list(State(s): State<AppState>, AdminUser(_): AdminUser) -> ApiResult<Vec<Account>> {
    Ok(Json(admin::list(&s.pool).await?))
}

#[derive(Serialize)]
struct TemporaryPassword {
    /// Shown once to the admin, who passes it on.
    password: String,
}

async fn reset_password(
    State(s): State<AppState>,
    AdminUser(a): AdminUser,
    Path(id): Path<Uuid>,
) -> ApiResult<TemporaryPassword> {
    let password = admin::reset_password(&s.pool, a.id, id).await?;
    tracing::info!(admin = %a.id, target = %id, "admin: password reset");
    Ok(Json(TemporaryPassword { password }))
}

async fn disable(
    State(s): State<AppState>,
    AdminUser(a): AdminUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Account> {
    let r = admin::disable(&s.pool, a.id, id).await?;
    tracing::info!(admin = %a.id, target = %id, "admin: account disabled");
    Ok(Json(r))
}

async fn enable(
    State(s): State<AppState>,
    AdminUser(a): AdminUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Account> {
    let r = admin::enable(&s.pool, a.id, id).await?;
    tracing::info!(admin = %a.id, target = %id, "admin: account enabled");
    Ok(Json(r))
}

async fn anonymize(
    State(s): State<AppState>,
    AdminUser(a): AdminUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Account> {
    let r = admin::anonymize(&s.pool, a.id, id).await?;
    tracing::info!(admin = %a.id, target = %id, "admin: account anonymized");
    Ok(Json(r))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    /// The account's address, typed again.
    email: String,
}

async fn delete(
    State(s): State<AppState>,
    AdminUser(a): AdminUser,
    Path(id): Path<Uuid>,
    Json(c): Json<Confirm>,
) -> Result<StatusCode, ApiError> {
    admin::delete(&s.pool, a.id, id, &c.email).await?;
    tracing::info!(admin = %a.id, target = %id, "admin: account deleted");
    Ok(StatusCode::NO_CONTENT)
}
