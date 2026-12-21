//! Meals, activities and the day summary.

use super::*;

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
    // A taken own food name is a conflict (#166).
    let riz = json!({ "name": "Riz", "kcal": 350, "protein": 7, "carbs": 78, "fat": 1 });
    assert_eq!(
        call(&app, "POST", "/foods/mine", Some(riz)).await.0,
        StatusCode::CREATED
    );
    let (st, body) = call(
        &app,
        "POST",
        "/foods/mine",
        Some(json!({ "name": "RÎZ", "kcal": 1, "protein": 0, "carbs": 0, "fat": 0 })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert!(body["error"]
        .as_str()
        .unwrap()
        .contains("already has this name"));
}
