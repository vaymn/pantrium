//! Goals, the questionnaire, recomputed and automatic goals.

use super::*;

/// Onboarding: estimate saves nothing; apply saves answers and goals; with sport in the goal
/// ("je ne note pas mes séances") logged activities give no bonus (no double counting).
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn onboarding_estimate_apply_and_no_double_counting(pool: PgPool) {
    let app = app(pool).await;
    let (_, p) = call(&app, "GET", "/profile", None).await;
    assert_eq!(
        (p["answers"].clone(), p["dismissed"].clone()),
        (Value::Null, json!(false))
    );

    let answers = json!({
        "sex": "male", "birth_year": 1990, "height_cm": 178, "weight_kg": 75, "body": "unknown",
        "work": "seated", "walking": "medium", "logs_sport": false,
        "sports": [{ "kind": "running", "sessions_per_week": 3, "minutes": 45 }],
        "aim": "maintain", "adjust_pct": 0, "conditions": []
    });
    let (st, e) = call(&app, "POST", "/profile/estimate", Some(answers.clone())).await;
    assert_eq!(st, StatusCode::OK, "{e}");
    assert_eq!(e["sport_in_goal"], true);
    assert!(e["sport_kcal"].as_f64().unwrap() > 0.0);
    // Nothing saved by an estimate.
    assert_eq!(
        call(&app, "GET", "/profile", None).await.1["answers"],
        Value::Null
    );

    let minor = json!({ "birth_year": 2015 });
    let mut bad = answers.clone();
    bad.as_object_mut()
        .unwrap()
        .extend(minor.as_object().unwrap().clone());
    assert_eq!(
        call(&app, "POST", "/profile/estimate", Some(bad)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let apply =
        json!({ "answers": answers, "kcal": 2500, "protein": 105, "carbs": 330, "fat": 80 });
    let (st, g) = call(&app, "POST", "/profile/apply", Some(apply)).await;
    assert_eq!(st, StatusCode::OK, "{g}");
    assert_eq!(
        (
            g["kcal"].clone(),
            g["weight_kg"].clone(),
            g["sport_in_goal"].clone()
        ),
        (json!(2500.0), json!(75.0), json!(true))
    );
    assert_eq!(
        call(&app, "GET", "/profile", None).await.1["answers"]["logs_sport"],
        false
    );

    // Editing goals by hand keeps the sport setting.
    let (_, g2) = call(&app, "PATCH", "/goals", Some(json!({ "kcal": 2500 }))).await;
    assert_eq!(g2["sport_in_goal"], true);

    // A logged run adds nothing: the usual sport is already in the goal.
    let act = json!({ "day": "2026-11-28", "name": "Course", "minutes": 45, "kcal": 500 });
    assert_eq!(
        call(&app, "POST", "/activities", Some(act)).await.0,
        StatusCode::CREATED
    );
    let (_, s) = call(&app, "GET", "/days/2026-11-28", None).await;
    assert_eq!(
        (s["bonus"]["kcal"].clone(), s["goals"]["kcal"].clone()),
        (json!(0.0), json!(2500.0))
    );
    let (_, r) = call(&app, "GET", "/days?from=2026-11-28&to=2026-11-28", None).await;
    assert_eq!(r[0]["goal_kcal"], 2500.0);

    // Logging sessions again turns the bonus back on.
    let logs = json!({ "answers": { "sex": "male", "birth_year": 1990, "height_cm": 178, "weight_kg": 75, "body": "unknown",
        "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" },
        "kcal": 2400, "protein": 105, "carbs": 315, "fat": 80 });
    assert_eq!(
        call(&app, "POST", "/profile/apply", Some(logs)).await.0,
        StatusCode::OK
    );
    let (_, s) = call(&app, "GET", "/days/2026-11-28", None).await;
    assert_eq!(
        (s["bonus"]["kcal"].clone(), s["goals"]["kcal"].clone()),
        (json!(250.0), json!(2650.0))
    );

    // "Plus tard".
    assert_eq!(
        call(&app, "POST", "/profile/dismiss", None).await.1["dismissed"],
        true
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn answers_are_saved_without_changing_goals(pool: PgPool) {
    let t = app(pool).await;
    let answers = json!({
        "sex": "female", "birth_year": 1990, "height_cm": 165, "weight_kg": 60, "body": "unknown",
        "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain"
    });
    let (_, before) = call(&t, "GET", "/goals", None).await;
    let (st, p) = call(
        &t,
        "PUT",
        "/profile/answers",
        Some(json!({ "answers": answers })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{p}");
    assert_eq!(p["answers"]["height_cm"], 165.0);
    assert_eq!(call(&t, "GET", "/goals", None).await.1, before);

    // With a weigh-in, the saved weight is the goals' one (the trend), not the typed one.
    let (st, _) = call(&t, "POST", "/weights", Some(json!({ "kg": 58.4 }))).await;
    assert!(st.is_success(), "{st}");
    let (_, p) = call(
        &t,
        "PUT",
        "/profile/answers",
        Some(json!({ "answers": answers })),
    )
    .await;
    assert_eq!(p["answers"]["weight_kg"], 58.4);
    // Invalid answers are refused, nothing saved.
    let mut bad = answers.clone();
    bad["height_cm"] = json!(20);
    let (st, _) = call(
        &t,
        "PUT",
        "/profile/answers",
        Some(json!({ "answers": bad })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        call(&t, "GET", "/profile", None).await.1["answers"]["height_cm"],
        165.0
    );
}

/// Goals recomputed with the trends (#193): proposed when the kcal goal moves by 50 or more,
/// applied only through /profile/apply, then nothing left to propose.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn goals_update_from_the_trends(pool: PgPool) {
    use chrono::Datelike;
    let app = app(pool).await;
    let today = pantrium_core::clock::today(chrono_tz::Europe::Paris);
    let day = |n: i64| (today - chrono::Duration::days(n)).to_string();
    let answers = json!({ "sex": "male", "birth_year": today.year() - 35, "height_cm": 178, "weight_kg": 90,
        "body": "unknown", "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" });
    let (_, est) = call(&app, "POST", "/profile/estimate", Some(answers.clone())).await;
    let apply = json!({ "answers": answers, "kcal": est["kcal"], "protein": est["protein"], "carbs": est["carbs"], "fat": est["fat"] });
    assert_eq!(
        call(&app, "POST", "/profile/apply", Some(apply)).await.0,
        StatusCode::OK
    );
    let (_, e) = call(&app, "GET", "/weights/expenditure", None).await;
    assert_eq!(e["update"], Value::Null);

    // Weighing 80 kg, body fat 24 and 26 %: a lower goal is proposed, nothing applied.
    for n in [3, 0] {
        call(
            &app,
            "POST",
            "/weights",
            Some(json!({ "day": day(n), "kg": 80 })),
        )
        .await;
        call(
            &app,
            "POST",
            "/measurements",
            Some(json!({ "day": day(n), "body_fat_pct": 24 + n / 3 * 2 })),
        )
        .await;
    }
    let (_, e) = call(&app, "GET", "/weights/expenditure", None).await;
    let u = &e["update"];
    assert!(u["kcal_change"].as_f64().unwrap() <= -50.0, "{e}");
    assert_eq!(u["weight_kg"], json!({ "before": 90.0, "after": 80.0 }));
    assert_eq!(u["body_fat_pct"], json!({ "before": null, "after": 25.0 }));
    assert_eq!(u["answers"]["body_fat_pct"], 25.0);
    let (_, g) = call(&app, "GET", "/goals", None).await;
    assert_eq!(g["kcal"], est["kcal"]);
    assert_eq!(
        call(&app, "GET", "/profile", None).await.1["answers"]["weight_kg"],
        90.0
    );

    let new = &u["estimate"];
    let apply = json!({ "answers": u["answers"], "kcal": new["kcal"], "protein": new["protein"], "carbs": new["carbs"], "fat": new["fat"] });
    let (st, g) = call(&app, "POST", "/profile/apply", Some(apply)).await;
    assert_eq!(
        (st, g["kcal"].clone()),
        (StatusCode::OK, new["kcal"].clone())
    );
    let (_, e) = call(&app, "GET", "/weights/expenditure", None).await;
    assert_eq!(e["update"], Value::Null, "{e}");
}

/// Automatic adjustments (#194): the setting, the day view telling it, seen, undo.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn goals_adjusted_automatically(pool: PgPool) {
    use chrono::Datelike;
    let app = app(pool).await;
    let today = pantrium_core::clock::today(chrono_tz::Europe::Paris);
    let answers = json!({ "sex": "male", "birth_year": today.year() - 35, "height_cm": 178, "weight_kg": 95,
        "body": "unknown", "work": "seated", "walking": "medium", "logs_sport": true, "aim": "maintain" });
    let (_, est) = call(&app, "POST", "/profile/estimate", Some(answers.clone())).await;
    let apply = json!({ "answers": answers, "kcal": est["kcal"], "protein": est["protein"], "carbs": est["carbs"], "fat": est["fat"] });
    call(&app, "POST", "/profile/apply", Some(apply)).await;
    call(&app, "POST", "/weights", Some(json!({ "kg": 80 }))).await;
    let uri = format!("/days/{today}");
    // Off: nothing told, goals unchanged.
    assert_eq!(
        call(&app, "GET", &uri, None).await.1["goals_adjusted"],
        Value::Null
    );
    assert_eq!(
        call(&app, "GET", "/goals", None).await.1["kcal"],
        est["kcal"]
    );

    let (st, g) = call(
        &app,
        "PATCH",
        "/goals",
        Some(json!({ "auto_adjust": true })),
    )
    .await;
    assert_eq!(
        (st, g["auto_adjust"].clone()),
        (StatusCode::OK, json!(true))
    );
    let (_, s) = call(&app, "GET", &uri, None).await;
    let a = &s["goals_adjusted"];
    assert_eq!(a["goals_before"]["kcal"], est["kcal"], "{s}");
    assert_eq!(s["base_goals"]["kcal"], a["goals_after"]["kcal"]);
    let id = a["id"].as_str().unwrap().to_string();
    assert_eq!(
        call(&app, "GET", "/goals/adjustments", None)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let (st, g) = call(&app, "POST", &format!("/goals/adjustments/{id}/undo"), None).await;
    assert_eq!(
        (st, g["kcal"].clone()),
        (StatusCode::OK, est["kcal"].clone())
    );
    let (st, _) = call(&app, "POST", &format!("/goals/adjustments/{id}/undo"), None).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        call(&app, "GET", &uri, None).await.1["goals_adjusted"],
        Value::Null
    );
    let (st, a) = call(&app, "POST", &format!("/goals/adjustments/{id}/seen"), None).await;
    assert_eq!(st, StatusCode::OK, "{a}");
    let missing = uuid::Uuid::new_v4();
    let (st, _) = call(
        &app,
        "POST",
        &format!("/goals/adjustments/{missing}/undo"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}
