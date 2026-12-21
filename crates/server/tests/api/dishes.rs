//! Dishes: eating from a batch, stock.

use super::*;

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
