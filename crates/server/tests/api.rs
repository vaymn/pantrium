use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use pantrium_server::{router, AppState};
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;

async fn app(pool: PgPool) -> Router {
    let user = pantrium_core::users::ensure_user(&pool, "test")
        .await
        .unwrap();
    router(AppState { pool, user })
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(b) => {
            req = req.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn meals_and_day_summary(pool: PgPool) {
    let app = app(pool).await;
    let meal = json!({ "day": "2026-11-28", "slot": "lunch", "name": "Soupe", "kcal": 300, "protein": 10, "carbs": 40, "fat": 8, "note": "bol de 400 ml" });
    let (st, m) = call(&app, "POST", "/meals", Some(meal)).await;
    assert_eq!(st, StatusCode::CREATED);
    let id = m["id"].as_str().unwrap().to_string();

    let (st, m) = call(
        &app,
        "PATCH",
        &format!("/meals/{id}"),
        Some(json!({ "kcal": 320 })),
    )
    .await;
    assert_eq!((st, m["kcal"].as_f64()), (StatusCode::OK, Some(320.0)));

    let act = json!({ "day": "2026-11-28", "name": "Marche", "minutes": 60, "kcal": 200 });
    assert_eq!(
        call(&app, "POST", "/activities", Some(act)).await.0,
        StatusCode::CREATED
    );

    let (st, s) = call(&app, "GET", "/days/2026-11-28", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(s["totals"]["kcal"], 320.0);
    assert_eq!(s["goals"]["kcal"], 2300.0);
    assert_eq!(s["meals"][0]["note"], "bol de 400 ml");

    let (_, r) = call(&app, "GET", "/days?from=2026-11-22&to=2026-11-28", None).await;
    assert_eq!(r.as_array().unwrap().len(), 7);

    assert_eq!(
        call(&app, "DELETE", &format!("/meals/{id}"), None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, "GET", &format!("/meals/{id}"), None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn validation_errors_are_422(pool: PgPool) {
    let app = app(pool).await;
    let bad = json!({ "day": "2026-11-28", "slot": "lunch", "name": "", "kcal": 1, "protein": 0, "carbs": 0, "fat": 0 });
    let (st, body) = call(&app, "POST", "/meals", Some(bad)).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["error"].as_str().unwrap().contains("name"));
    assert_eq!(
        call(&app, "PATCH", "/goals", Some(json!({ "kcal": -5 })))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn dish_flow(pool: PgPool) {
    let app = app(pool).await;
    let dish = json!({ "kind": "batch", "name": "Chili", "portions": 6, "macros_for": "total", "default_slot": "dinner",
                       "kcal": 3600, "protein": 240, "carbs": 360, "fat": 120 });
    let (st, d) = call(&app, "POST", "/dishes", Some(dish)).await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(d["kcal"], 600.0);
    let id = d["id"].as_str().unwrap().to_string();

    let (st, e) = call(
        &app,
        "POST",
        &format!("/dishes/{id}/eat"),
        Some(json!({ "day": "2026-11-28" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(e["dish"]["portions_left"], 5.0);
    assert_eq!(e["meal"]["slot"], "dinner");

    let (st, _) = call(
        &app,
        "POST",
        &format!("/dishes/{id}/eat"),
        Some(json!({ "day": "2026-11-28", "portions": 9 })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    let (st, d) = call(
        &app,
        "POST",
        &format!("/dishes/{id}/stock"),
        Some(json!({ "delta": -1 })),
    )
    .await;
    assert_eq!(
        (st, d["portions_left"].as_f64()),
        (StatusCode::OK, Some(4.0))
    );
    let (_, d) = call(
        &app,
        "PATCH",
        &format!("/dishes/{id}"),
        Some(json!({ "portions_left": 2 })),
    )
    .await;
    assert_eq!(d["portions_left"], 2.0);
    let (_, list) = call(&app, "GET", "/dishes", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(
        call(&app, "DELETE", &format!("/dishes/{id}"), None).await.0,
        StatusCode::NO_CONTENT
    );
}
