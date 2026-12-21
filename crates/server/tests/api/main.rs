//! API tests through the whole router (`tower::oneshot`), one module per area; shared helpers
//! here.

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};

use http_body_util::BodyExt;

use pantrium_server::{app as build_app, AppState};

use serde_json::{json, Value};

use sqlx::PgPool;

use tower::ServiceExt;

use uuid::Uuid;

/// The full app plus credentials of a test user.
struct T {
    router: Router,
    /// `Authorization` header value; `None` sends the request anonymously.
    auth: Option<String>,
    cookie: Option<String>,
}

fn state(pool: PgPool) -> AppState {
    AppState {
        pool,
        tz: chrono_tz::Europe::Paris,
        secure_cookie: true,
        trust_proxy: false,
        allowed_hosts: vec!["localhost".into()],
        login_limiter: Default::default(),
        signup: true,
        signup_limiter: Default::default(),
    }
}

async fn app(pool: PgPool) -> T {
    let id = pantrium_core::auth::set_password(&pool, "test@exemple.fr", "mot de passe test")
        .await
        .unwrap();
    let (_, secret) = pantrium_core::auth::create_token(&pool, id, "tests")
        .await
        .unwrap();
    T {
        router: build_app(state(pool), None),
        auth: Some(format!("Bearer {secret}")),
        cookie: None,
    }
}

async fn raw(app: &T, method: &str, uri: &str, body: Option<Value>) -> axum::response::Response {
    let uri = if uri.starts_with("/mcp") || uri.starts_with("/api") {
        uri.to_string()
    } else {
        format!("/api{uri}")
    };
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "localhost");
    if let Some(a) = &app.auth {
        req = req.header("authorization", a);
    }
    if let Some(c) = &app.cookie {
        req = req.header("cookie", c);
    }
    let body = match body {
        Some(b) => {
            req = req
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    app.router
        .clone()
        .oneshot(req.body(body).unwrap())
        .await
        .unwrap()
}

async fn call(app: &T, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let res = raw(app, method, uri, body).await;
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Logs `email` in through the API and returns the session cookie (`name=value`).
async fn session_cookie(t: &T, email: &str, password: &str) -> String {
    let anon = T {
        router: t.router.clone(),
        auth: None,
        cookie: None,
    };
    let res = raw(
        &anon,
        "POST",
        "/auth/login",
        Some(json!({ "email": email, "password": password })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    res.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

mod admin;
mod auth;
mod body;
mod dishes;
mod foods;
mod goals;
mod journal;
mod recipes;
