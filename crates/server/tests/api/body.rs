//! Weigh-ins, observed expenditure, measurements.

use super::*;

/// Weigh-ins: one per day, 7-day trend, goal weight follows the trend; after 14+ days with meals,
/// the observed expenditure and a proposed adjustment (never applied by itself).
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn weights_trend_and_observed_expenditure(pool: PgPool) {
    use chrono::Datelike;
    let app = app(pool).await;
    let today = pantrium_core::clock::today(chrono_tz::Europe::Paris);
    let day = |n: i64| (today - chrono::Duration::days(n)).to_string();

    // Not enough data yet.
    let (_, e) = call(&app, "GET", "/weights/expenditure", None).await;
    assert_eq!(
        (e["ready"].clone(), e["observed"].clone()),
        (json!(false), Value::Null)
    );
    assert!(e["missing"].as_str().unwrap().contains("14"));

    // Questionnaire: seated man, maintain.
    let answers = json!({ "sex": "male", "birth_year": today.year() - 35, "height_cm": 178, "weight_kg": 80,
        "body": "unknown", "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" });
    let (_, est) = call(&app, "POST", "/profile/estimate", Some(answers.clone())).await;
    let apply = json!({ "answers": answers, "kcal": est["kcal"], "protein": est["protein"], "carbs": est["carbs"], "fat": est["fat"] });
    assert_eq!(
        call(&app, "POST", "/profile/apply", Some(apply)).await.0,
        StatusCode::OK
    );

    // 21 days eating 3000 kcal while losing 0.5 kg a week: observed ≈ 3000 + 0.5 / 7 × 7700 = 3550.
    for n in (0..21).rev() {
        let kg = 80.0 - (20 - n) as f64 * 0.5 / 7.0;
        let (st, w) = call(
            &app,
            "POST",
            "/weights",
            Some(json!({ "day": day(n), "kg": kg })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{w}");
        let meal = json!({ "day": day(n), "slot": "lunch", "name": "Repas", "kcal": 3000, "protein": 150, "carbs": 350, "fat": 100 });
        assert_eq!(
            call(&app, "POST", "/meals", Some(meal)).await.0,
            StatusCode::CREATED
        );
        // A 300 kcal session every other day: the whole of it is expected spending (sessions logged).
        if n % 2 == 0 {
            let act = json!({ "day": day(n), "name": "Vélo", "minutes": 40, "kcal": 300 });
            assert_eq!(
                call(&app, "POST", "/activities", Some(act)).await.0,
                StatusCode::CREATED
            );
        }
    }
    // A second weigh-in the same day replaces the first.
    call(
        &app,
        "POST",
        "/weights",
        Some(json!({ "kg": 78.6, "note": "le soir" })),
    )
    .await;
    let (_, list) = call(
        &app,
        "GET",
        &format!("/weights?from={}&to={}", day(6), day(0)),
        None,
    )
    .await;
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 7);
    assert_eq!(
        (list[6]["kg"].clone(), list[6]["note"].clone()),
        (json!(78.6), json!("le soir"))
    );
    // The goal weight follows the trend (mean of the last 7 days), not the last weigh-in.
    let trend = list[6]["trend"].as_f64().unwrap();
    assert!(trend > 78.6 && trend < 79.2, "{trend}");
    assert_eq!(
        call(&app, "GET", "/goals", None).await.1["weight_kg"],
        trend
    );

    let (_, e) = call(&app, "GET", "/weights/expenditure", None).await;
    assert_eq!(e["ready"], true, "{e}");
    let observed = e["observed"].as_f64().unwrap();
    assert!((observed - 3550.0).abs() < 80.0, "{e}");
    assert!(e["slope_kg_week"].as_f64().unwrap() < -0.4, "{e}");
    // Expected = maintenance (trend weight) + the whole logged sport (11 sessions × 300 / 21 days).
    let sport = e["sport"].as_f64().unwrap();
    assert!((sport - 157.0).abs() < 1.0, "{e}");
    let maintenance = e["proposal"]["estimate"]["maintenance"].as_f64().unwrap() / 1.05;
    assert!(
        (e["expected"].as_f64().unwrap() - (maintenance + sport)).abs() < 3.0,
        "{e}"
    );
    // The proposal carries the answers to save: adjustment and trend weight.
    assert_eq!(e["proposal"]["answers"]["adjust_pct"], 5);
    assert_eq!(e["proposal"]["answers"]["weight_kg"], e["trend_kg"]);
    // Far above the questionnaire's ~2400: one +5 % step proposed, nothing applied.
    assert!(e["gap"].as_f64().unwrap() > 100.0, "{e}");
    assert_eq!(e["proposal"]["adjust_pct"], 5, "{e}");
    assert_eq!(
        call(&app, "GET", "/profile", None).await.1["answers"]["adjust_pct"],
        0
    );
    // The adjustment proposal carries the trend weight: no separate update.
    assert_eq!(e["update"], Value::Null);

    assert_eq!(
        call(&app, "DELETE", &format!("/weights/{}", day(0)), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, "DELETE", &format!("/weights/{}", day(0)), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "POST", "/weights", Some(json!({ "kg": 5 })))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let tomorrow = (today + chrono::Duration::days(1)).to_string();
    let future = json!({ "day": tomorrow, "kg": 79 });
    assert_eq!(
        call(&app, "POST", "/weights", Some(future)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

/// Measurements (#186): the same day completes the entry, `null` clears one value, errors are 422.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn measurements_complete_the_day(pool: PgPool) {
    let app = app(pool).await;
    let today = pantrium_core::clock::today(chrono_tz::Europe::Paris).to_string();
    let (st, m) = call(
        &app,
        "POST",
        "/measurements",
        Some(json!({ "waist": 90.5 })),
    )
    .await;
    assert_eq!(
        (st, m["day"].as_str()),
        (StatusCode::OK, Some(today.as_str()))
    );
    let (st, m) = call(
        &app,
        "POST",
        "/measurements",
        Some(json!({ "hips": 100, "neck": 38 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{m}");
    assert_eq!(
        (m["waist"].clone(), m["hips"].clone()),
        (json!(90.5), json!(100.0))
    );
    let (st, m) = call(&app, "POST", "/measurements", Some(json!({ "neck": null }))).await;
    assert_eq!(st, StatusCode::OK, "{m}");
    assert_eq!(
        (m["neck"].clone(), m["waist"].clone()),
        (Value::Null, json!(90.5))
    );

    for bad in [
        json!({}),
        json!({ "waist": 5 }),
        json!({ "belly": 90 }),
        json!({ "body_fat_pct": 2 }),
        json!({ "body_fat_pct": 71 }),
    ] {
        let (st, e) = call(&app, "POST", "/measurements", Some(bad.clone())).await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{bad} → {e}");
    }

    let (_, l) = call(
        &app,
        "GET",
        &format!("/measurements?from={today}&to={today}"),
        None,
    )
    .await;
    assert_eq!(l.as_array().unwrap().len(), 1);
    assert_eq!(l[0]["hips"], json!(100.0));
    let uri = format!("/measurements/{today}");
    assert_eq!(
        call(&app, "DELETE", &uri, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, "DELETE", &uri, None).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, l) = call(
        &app,
        "GET",
        &format!("/measurements?from={today}&to={today}"),
        None,
    )
    .await;
    assert_eq!(l, json!([]));
}
