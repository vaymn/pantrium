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

/// Texts of a recipe's steps.
fn step_texts(r: &Value) -> Vec<&str> {
    r["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect()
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

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn anonymous_requests_are_rejected(pool: PgPool) {
    let mut t = app(pool).await;
    t.auth = None;
    for uri in [
        "/days/2026-11-28",
        "/meals?day=2026-11-28",
        "/dishes",
        "/goals",
        "/tokens",
        "/auth/me",
        "/measurements?from=2026-11-01&to=2026-11-28",
    ] {
        assert_eq!(
            call(&t, "GET", uri, None).await.0,
            StatusCode::UNAUTHORIZED,
            "{uri}"
        );
    }
    t.auth = Some("Bearer pnt_wrong".into());
    assert_eq!(
        call(&t, "GET", "/goals", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = call(&t, "GET", "/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["version"], pantrium_server::version());
    assert!(!pantrium_server::version().starts_with('v'));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn cookie_login_flow(pool: PgPool) {
    let mut t = app(pool).await;
    t.auth = None;
    let bad = json!({ "email": "test@exemple.fr", "password": "faux mot de passe" });
    assert_eq!(
        call(&t, "POST", "/auth/login", Some(bad)).await.0,
        StatusCode::UNAUTHORIZED
    );

    let res = raw(
        &t,
        "POST",
        "/auth/login",
        Some(json!({ "email": "test@exemple.fr", "password": "mot de passe test" })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let set_cookie = res.headers()["set-cookie"].to_str().unwrap().to_string();
    assert!(
        set_cookie.contains("HttpOnly")
            && set_cookie.contains("Secure")
            && set_cookie.contains("SameSite=Lax")
    );
    t.cookie = Some(set_cookie.split(';').next().unwrap().to_string());

    let (st, me) = call(&t, "GET", "/auth/me", None).await;
    assert_eq!(
        (st, me["email"].as_str()),
        (StatusCode::OK, Some("test@exemple.fr"))
    );

    // Tokens can be managed from the browser session.
    let (st, created) = call(&t, "POST", "/tokens", Some(json!({ "name": "Claude" }))).await;
    assert_eq!(st, StatusCode::CREATED);
    assert!(created["secret"].as_str().unwrap().starts_with("pnt_"));
    let (_, list) = call(&t, "GET", "/tokens", None).await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert!(list[0].get("secret").is_none());

    assert_eq!(
        call(&t, "POST", "/auth/logout", None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&t, "GET", "/auth/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn remote_mcp_uses_the_token_user(pool: PgPool) {
    let t = app(pool.clone()).await;
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } } });
    let (st, r) = call(&t, "POST", "/mcp", Some(init.clone())).await;
    assert_eq!(st, StatusCode::OK, "{r}");

    let log = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "log_meal", "arguments":
        { "day": "2026-11-28", "slot": "lunch", "name": "Soupe", "kcal": 300, "protein": 10, "carbs": 40, "fat": 8 } } });
    let res = raw(&t, "POST", "/mcp", Some(log)).await;
    assert_eq!(res.status(), StatusCode::OK);
    // The meal belongs to the token's user, visible through the API with the same token.
    let (_, day) = call(&t, "GET", "/days/2026-11-28", None).await;
    assert_eq!(day["meals"][0]["name"], "Soupe", "{day}");

    let anon = T {
        router: t.router.clone(),
        auth: None,
        cookie: None,
    };
    let res = raw(&anon, "POST", "/mcp", Some(init)).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(res.headers()["www-authenticate"], "Bearer");
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn login_is_throttled(pool: PgPool) {
    let mut t = app(pool).await;
    t.auth = None;
    let bad = json!({ "email": "test@exemple.fr", "password": "faux mot de passe" });
    for _ in 0..5 {
        assert_eq!(
            call(&t, "POST", "/auth/login", Some(bad.clone())).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        call(&t, "POST", "/auth/login", Some(bad.clone())).await.0,
        StatusCode::UNAUTHORIZED
    );
    let res = raw(
        &t,
        "POST",
        "/auth/login",
        Some(json!({ "email": "test@exemple.fr", "password": "mot de passe test" })),
    )
    .await;
    assert_eq!(
        res.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "blocked even with the right password"
    );
    assert!(res.headers().contains_key("retry-after"));

    t.auth = Some("bearer pnt_wrong".into());
    assert_eq!(
        call(&t, "GET", "/goals", None).await.0,
        StatusCode::UNAUTHORIZED
    );
}

/// Without a trusted proxy, a forged `X-Forwarded-For` per attempt must not reset the count.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn forged_forwarded_for_does_not_bypass_throttling(pool: PgPool) {
    let t = app(pool).await;
    let attempt = |i: u32, password: &str| {
        let body = json!({ "email": "test@exemple.fr", "password": password }).to_string();
        let req = Request::builder()
            .method("POST")
            .uri("/api/auth/login")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("x-forwarded-for", format!("10.0.0.{i}"))
            .body(Body::from(body))
            .unwrap();
        t.router.clone().oneshot(req)
    };
    for i in 0..6 {
        assert_eq!(
            attempt(i, "faux").await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        attempt(99, "mot de passe test").await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn recipe_flow(pool: PgPool) {
    let t = app(pool).await;
    let (st, oeuf) = call(&t, "POST", "/foods/mine", Some(json!({ "name": "Œuf", "unit": "piece", "kcal": 87, "protein": 7.5, "carbs": 0.42, "fat": 6 }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let r = json!({ "name": "Omelette", "portions": 1, "items": [{ "own_food_id": oeuf["id"], "quantity": 3 }], "steps": ["Battre", "Cuire"] });
    let (st, recipe) = call(&t, "POST", "/recipes", Some(r)).await;
    assert_eq!(st, StatusCode::CREATED, "{recipe}");
    assert_eq!(recipe["total"]["kcal"], 261.0);
    assert_eq!(recipe["items"][0]["own_food"]["name"], "Œuf");
    assert_eq!(recipe["items"][0]["per_unit"]["kcal"], 87.0);
    assert_eq!(step_texts(&recipe), ["Battre", "Cuire"]);
    let id = recipe["id"].as_str().unwrap();
    let (st, upd) = call(
        &t,
        "PATCH",
        &format!("/recipes/{id}"),
        Some(json!({ "steps": ["Cuire", "", "Battre"] })),
    )
    .await;
    assert_eq!(
        (st, step_texts(&upd)),
        (StatusCode::OK, vec!["Cuire", "Battre"])
    );
    let (st, _) = call(
        &t,
        "PATCH",
        &format!("/recipes/{id}"),
        Some(json!({ "steps": ["x".repeat(1001)] })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, copy) = call(
        &t,
        "POST",
        &format!("/recipes/{id}/duplicate"),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        (st, copy["name"].as_str()),
        (StatusCode::CREATED, Some("Omelette (copie)"))
    );
    assert_eq!(step_texts(&copy), ["Cuire", "Battre"]);
    assert_ne!(copy["id"], recipe["id"]);
    // A malformed step says what is wrong (not just "did not match any variant").
    let (st, body) = call(
        &t,
        "PATCH",
        &format!("/recipes/{id}"),
        Some(json!({ "steps": [{ "text": "x", "items": [{ "ingredient": oeuf["id"] }] }] })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    // TODO: the JSON rejection body comes back empty; assert the message once it is forwarded.
    let _ = body;
    // No body at all is accepted too.
    let (st, copy2) = call(&t, "POST", &format!("/recipes/{id}/duplicate"), None).await;
    assert_eq!(
        (st, copy2["name"].as_str()),
        (StatusCode::CREATED, Some("Omelette (copie 2)"))
    );
    let (st, dish) = call(
        &t,
        "POST",
        &format!("/recipes/{id}/cook"),
        Some(json!({ "scale": 2 })),
    )
    .await;
    assert_eq!(
        (st, dish["portions"].as_f64()),
        (StatusCode::CREATED, Some(2.0))
    );
    // The own food changes or goes freely; the recipe keeps its copy, and refreshes from it
    // while it exists.
    let food = format!("/foods/mine/{}", oeuf["id"].as_str().unwrap());
    let item = recipe["items"][0]["id"].as_str().unwrap();
    let refresh = format!("/recipes/{id}/items/{item}/refresh");
    let (st, _) = call(&t, "PATCH", &food, Some(json!({ "kcal": 90 }))).await;
    assert_eq!(st, StatusCode::OK);
    let (_, kept) = call(&t, "GET", &format!("/recipes/{id}"), None).await;
    assert_eq!(kept["total"]["kcal"], 261.0);
    let (st, fresh) = call(&t, "POST", &refresh, None).await;
    assert_eq!(
        (st, fresh["total"]["kcal"].clone()),
        (StatusCode::OK, json!(270.0))
    );
    assert_eq!(
        call(&t, "DELETE", &food, None).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, kept) = call(&t, "GET", &format!("/recipes/{id}"), None).await;
    assert_eq!(
        (
            kept["total"]["kcal"].clone(),
            kept["items"][0]["own_food"].clone()
        ),
        (json!(270.0), Value::Null)
    );
    assert_eq!(
        call(&t, "POST", &refresh, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

/// The SPA owns every non-API path (bookmarkable views); an unknown API path stays a JSON 404.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn spa_routes_serve_the_index_and_unknown_api_paths_are_json_404(pool: PgPool) {
    let dir = std::env::temp_dir().join(format!("pantrium-spa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><title>spa-index</title>",
    )
    .unwrap();
    let router = build_app(state(pool), Some(dir.to_str().unwrap()));
    let get = |uri: &str| {
        let router = router.clone();
        let uri = uri.to_string();
        async move {
            let res = router
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("host", "localhost")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = res.status();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            (status, String::from_utf8_lossy(&bytes).into_owned())
        }
    };
    for uri in [
        "/",
        "/jour",
        "/jour/2026-11-29",
        "/calendrier/2026-11",
        "/historique?periode=30",
        "/recettes/ingredients",
        "/recettes/0b8f",
        "/plats",
        "/nimporte/quoi",
    ] {
        let (status, body) = get(uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(body.contains("spa-index"), "{uri}: {body}");
    }
    for uri in ["/api/nope", "/api/recipes/x/y/z"] {
        let (status, body) = get(uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        let json: Value =
            serde_json::from_str(&body).unwrap_or_else(|_| panic!("{uri}: not JSON: {body}"));
        assert!(json["error"].is_string(), "{uri}: {body}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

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

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn signup_flow(pool: PgPool) {
    let mut t = app(pool.clone()).await;
    t.auth = None;
    let (st, cfg) = call(&t, "GET", "/auth/config", None).await;
    assert_eq!((st, cfg["signup"].as_bool()), (StatusCode::OK, Some(true)));

    let body = |email: &str, password: &str| json!({ "email": email, "password": password, "first_name": "Marie" });
    let res = raw(
        &t,
        "POST",
        "/auth/signup",
        Some(body("Marie@Exemple.fr", "une phrase assez longue")),
    )
    .await;
    assert_eq!(res.status(), StatusCode::CREATED);
    let set_cookie = res.headers()["set-cookie"].to_str().unwrap().to_string();
    assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Lax"));
    t.cookie = Some(set_cookie.split(';').next().unwrap().to_string());
    let (st, me) = call(&t, "GET", "/auth/me", None).await;
    assert_eq!(
        (st, me["email"].as_str()),
        (StatusCode::OK, Some("marie@exemple.fr"))
    );
    // The new account sees default goals and none of the test user's data.
    let (_, goals) = call(&t, "GET", "/goals", None).await;
    assert_eq!(goals["kcal"], 2200.0);
    t.cookie = None;

    // Taken address (any case): 409; invalid input: 422 with a French message.
    let (st, err) = call(
        &t,
        "POST",
        "/auth/signup",
        Some(body("MARIE@exemple.fr", "une autre phrase longue")),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert!(err["error"].as_str().unwrap().contains("existe déjà"));
    let (st, err) = call(
        &t,
        "POST",
        "/auth/signup",
        Some(body("x@exemple.fr", "qwertyuiop")),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(err["error"].as_str().unwrap().contains("facile à deviner"));
    // Unknown fields are refused.
    let (st, _) = call(
        &t,
        "POST",
        "/auth/signup",
        Some(json!({ "email": "y@exemple.fr", "password": "une phrase assez longue", "role": "admin" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    // Five attempts reaching the database per IP and hour (two so far: created, taken). Refused
    // input is answered first and not counted.
    for _ in 0..4 {
        let (st, _) = call(
            &t,
            "POST",
            "/auth/signup",
            Some(body("z@exemple.fr", "court")),
        )
        .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    }
    for i in 0..3 {
        let (st, _) = call(
            &t,
            "POST",
            "/auth/signup",
            Some(body(&format!("z{i}@exemple.fr"), "une phrase assez longue")),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED, "z{i}");
    }
    let res = raw(
        &t,
        "POST",
        "/auth/signup",
        Some(body("w@exemple.fr", "une phrase assez longue")),
    )
    .await;
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(res.headers().contains_key("retry-after"));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE email = 'w@exemple.fr'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn signup_can_be_closed(pool: PgPool) {
    let mut s = state(pool.clone());
    s.signup = false;
    let t = T {
        router: build_app(s, None),
        auth: None,
        cookie: None,
    };
    let (_, cfg) = call(&t, "GET", "/auth/config", None).await;
    assert_eq!(cfg["signup"], false);
    let (st, _) = call(
        &t,
        "POST",
        "/auth/signup",
        Some(json!({ "email": "x@exemple.fr", "password": "une phrase assez longue" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn auth_writes_only_accept_json(pool: PgPool) {
    // A cross-site HTML form can only send form or text bodies: refused before any work.
    let t = app(pool).await;
    for uri in ["/api/auth/signup", "/api/auth/login"] {
        let res = t
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("host", "localhost")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(
                        "email=x%40exemple.fr&password=une+phrase+assez+longue",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE, "{uri}");
    }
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

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn names_are_patched(pool: PgPool) {
    let t = app(pool).await;
    let (st, me) = call(&t, "GET", "/auth/me", None).await;
    assert_eq!((st, &me["first_name"]), (StatusCode::OK, &Value::Null));
    let (st, me) = call(
        &t,
        "PATCH",
        "/auth/me",
        Some(json!({ "first_name": "  Marie ", "last_name": "Durand" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{me}");
    assert_eq!(
        (me["first_name"].as_str(), me["last_name"].as_str()),
        (Some("Marie"), Some("Durand"))
    );
    // Absent = unchanged, null or empty = cleared; the login address never changes here.
    let (_, me) = call(&t, "PATCH", "/auth/me", Some(json!({ "last_name": "" }))).await;
    assert_eq!(
        (me["first_name"].as_str(), &me["last_name"]),
        (Some("Marie"), &Value::Null)
    );
    let (_, me) = call(&t, "PATCH", "/auth/me", Some(json!({ "first_name": null }))).await;
    assert_eq!(me["first_name"], Value::Null);
    assert_eq!(me["email"], "test@exemple.fr");
    let (st, _) = call(
        &t,
        "PATCH",
        "/auth/me",
        Some(json!({ "email": "autre@exemple.fr" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, _) = call(
        &t,
        "PATCH",
        "/auth/me",
        Some(json!({ "first_name": "a".repeat(81) })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn password_change_closes_other_sessions_only(pool: PgPool) {
    let t = app(pool).await;
    // Two browser sessions; the change is made from the first one.
    let mine = session_cookie(&t, "test@exemple.fr", "mot de passe test").await;
    let other = session_cookie(&t, "test@exemple.fr", "mot de passe test").await;
    let as_cookie = |c: &str| T {
        router: t.router.clone(),
        auth: None,
        cookie: Some(c.to_string()),
    };
    let me = as_cookie(&mine);

    let (st, e) = call(
        &me,
        "POST",
        "/auth/password",
        Some(json!({ "current": "pas le bon", "new": "une nouvelle phrase longue" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(e["error"].as_str().unwrap().contains("actuel incorrect"));
    let (st, e) = call(
        &me,
        "POST",
        "/auth/password",
        Some(json!({ "current": "mot de passe test", "new": "qwertyuiop" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(e["error"].as_str().unwrap().contains("facile à deviner"));
    // Nothing changed yet: the other session still works.
    assert_eq!(
        call(&as_cookie(&other), "GET", "/auth/me", None).await.0,
        StatusCode::OK
    );

    let (st, _) = call(
        &me,
        "POST",
        "/auth/password",
        Some(json!({ "current": "mot de passe test", "new": "une nouvelle phrase longue" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(call(&me, "GET", "/auth/me", None).await.0, StatusCode::OK);
    assert_eq!(
        call(&as_cookie(&other), "GET", "/auth/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    // The API token still works; the new password logs in, the old one no longer.
    assert_eq!(call(&t, "GET", "/auth/me", None).await.0, StatusCode::OK);
    session_cookie(&t, "test@exemple.fr", "une nouvelle phrase longue").await;
    let anon = T {
        router: t.router.clone(),
        auth: None,
        cookie: None,
    };
    let (st, _) = call(
        &anon,
        "POST",
        "/auth/login",
        Some(json!({ "email": "test@exemple.fr", "password": "mot de passe test" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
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

/// Wrong current passwords are throttled under their own key: the caller's IP gets blocked,
/// but the account can still log in from elsewhere.
#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn password_change_is_throttled_apart_from_login(pool: PgPool) {
    pantrium_core::auth::set_password(&pool, "test@exemple.fr", "mot de passe test")
        .await
        .unwrap();
    let router = build_app(
        AppState {
            trust_proxy: true,
            ..state(pool)
        },
        None,
    );
    let send = |uri: &str, ip: &str, cookie: Option<&str>, body: Value| {
        let mut req = Request::builder()
            .method("POST")
            .uri(uri)
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("x-forwarded-for", ip);
        if let Some(c) = cookie {
            req = req.header("cookie", c);
        }
        router
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
    };
    let login = |ip: &'static str| {
        send(
            "/api/auth/login",
            ip,
            None,
            json!({ "email": "test@exemple.fr", "password": "mot de passe test" }),
        )
    };
    let res = login("10.0.0.1").await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let change = |current: &str| {
        send(
            "/api/auth/password",
            "10.0.0.1",
            Some(&cookie),
            json!({ "current": current, "new": "une nouvelle phrase longue" }),
        )
    };
    let mut blocked = false;
    for _ in 0..10 {
        let st = change("pas le bon").await.unwrap().status();
        if st == StatusCode::TOO_MANY_REQUESTS {
            blocked = true;
            break;
        }
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert!(blocked, "wrong current passwords are never throttled");
    // Even the right one is refused while blocked.
    assert_eq!(
        change("mot de passe test").await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    // The account itself is not locked: even past the per-account login limit (20 failures),
    // spread over addresses so that none of them is blocked, logging in still works with the
    // unchanged password.
    for i in 0..25 {
        let st = send(
            "/api/auth/password",
            &format!("10.0.1.{i}"),
            Some(&cookie),
            json!({ "current": "pas le bon", "new": "une nouvelle phrase longue" }),
        )
        .await
        .unwrap()
        .status();
        // Password changes for this account end up blocked themselves: that is fine.
        assert!(
            st == StatusCode::UNPROCESSABLE_ENTITY || st == StatusCode::TOO_MANY_REQUESTS,
            "{st}"
        );
    }
    assert_eq!(login("10.0.0.2").await.unwrap().status(), StatusCode::OK);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn tokens_are_renamed_by_their_owner_only(pool: PgPool) {
    let t = app(pool.clone()).await;
    let (st, created) = call(&t, "POST", "/tokens", Some(json!({ "name": "Claude" }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let id = created["id"].as_str().unwrap().to_string();
    let secret = created["secret"].as_str().unwrap().to_string();
    let uri = format!("/tokens/{id}");

    let (st, r) = call(
        &t,
        "PATCH",
        &uri,
        Some(json!({ "name": "  Claude Code  " })),
    )
    .await;
    assert_eq!(
        (st, r["name"].as_str()),
        (StatusCode::OK, Some("Claude Code"))
    );
    let (_, list) = call(&t, "GET", "/tokens", None).await;
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == id.as_str() && x["name"] == "Claude Code"));
    // 1 to 80 characters, nothing else.
    for bad in [json!({ "name": "  " }), json!({ "name": "x".repeat(81) })] {
        assert_eq!(
            call(&t, "PATCH", &uri, Some(bad)).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        call(
            &t,
            "PATCH",
            &uri,
            Some(json!({ "name": "a", "secret": "x" }))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &t,
            "PATCH",
            &format!("/tokens/{}", uuid::Uuid::new_v4()),
            Some(json!({ "name": "x" }))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    // The renamed token still works.
    let renamed = T {
        router: t.router.clone(),
        auth: Some(format!("Bearer {secret}")),
        cookie: None,
    };
    assert_eq!(
        call(&renamed, "GET", "/auth/me", None).await.0,
        StatusCode::OK
    );

    // Another user can neither rename nor see it: 404, and the name is unchanged.
    let other =
        pantrium_core::auth::set_password(&pool, "autre@exemple.fr", "une autre phrase longue")
            .await
            .unwrap();
    let (_, other_secret) = pantrium_core::auth::create_token(&pool, other, "x")
        .await
        .unwrap();
    let them = T {
        router: t.router.clone(),
        auth: Some(format!("Bearer {other_secret}")),
        cookie: None,
    };
    assert_eq!(
        call(&them, "PATCH", &uri, Some(json!({ "name": "pris" })))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (_, list) = call(&t, "GET", "/tokens", None).await;
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["name"] == "Claude Code"));
    assert!(!list.as_array().unwrap().iter().any(|x| x["name"] == "pris"));
}

// --- Account administration (#144) ---

const ADMIN: &str = "admin@exemple.fr";
const ADMIN_PW: &str = "phrase de l'administratrice";

/// `t` (test@exemple.fr, with a token and a meal) plus an admin's browser session.
async fn with_admin(pool: &PgPool) -> (T, T, Uuid) {
    let t = app(pool.clone()).await;
    let meal = json!({ "day": "2026-11-28", "slot": "lunch", "name": "Soupe", "kcal": 300, "protein": 10, "carbs": 40, "fat": 8 });
    assert_eq!(
        call(&t, "POST", "/meals", Some(meal)).await.0,
        StatusCode::CREATED
    );
    pantrium_core::auth::set_password(pool, ADMIN, ADMIN_PW)
        .await
        .unwrap();
    pantrium_core::admin::set_admin(pool, ADMIN).await.unwrap();
    let admin = T {
        router: t.router.clone(),
        auth: None,
        cookie: Some(session_cookie(&t, ADMIN, ADMIN_PW).await),
    };
    let id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'test@exemple.fr'")
        .fetch_one(pool)
        .await
        .unwrap();
    (t, admin, id)
}

fn as_session(t: &T, cookie: String) -> T {
    T {
        router: t.router.clone(),
        auth: None,
        cookie: Some(cookie),
    }
}

async fn login_status(t: &T, email: &str, password: &str) -> StatusCode {
    let anon = T {
        router: t.router.clone(),
        auth: None,
        cookie: None,
    };
    call(
        &anon,
        "POST",
        "/auth/login",
        Some(json!({ "email": email, "password": password })),
    )
    .await
    .0
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_routes_are_for_admin_sessions_only(pool: PgPool) {
    let (t, admin, id) = with_admin(&pool).await;
    let routes = [
        ("GET", "/admin/users".to_string(), None),
        ("POST", format!("/admin/users/{id}/reset-password"), None),
        ("POST", format!("/admin/users/{id}/disable"), None),
        ("POST", format!("/admin/users/{id}/enable"), None),
        ("POST", format!("/admin/users/{id}/anonymize"), None),
        (
            "DELETE",
            format!("/admin/users/{id}"),
            Some(json!({ "email": "test@exemple.fr" })),
        ),
    ];
    // A user's session, a user's token, and even an admin's token: 403. Anonymous: 401.
    let user_session = as_session(
        &t,
        session_cookie(&t, "test@exemple.fr", "mot de passe test").await,
    );
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(ADMIN)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (_, admin_secret) = pantrium_core::auth::create_token(&pool, admin_id, "agent")
        .await
        .unwrap();
    let admin_token = T {
        router: t.router.clone(),
        auth: Some(format!("Bearer {admin_secret}")),
        cookie: None,
    };
    let anon = T {
        router: t.router.clone(),
        auth: None,
        cookie: None,
    };
    for (method, uri, body) in &routes {
        for (who, caller, expected) in [
            ("user session", &user_session, StatusCode::FORBIDDEN),
            ("user token", &t, StatusCode::FORBIDDEN),
            ("admin token", &admin_token, StatusCode::FORBIDDEN),
            ("anonymous", &anon, StatusCode::UNAUTHORIZED),
        ] {
            assert_eq!(
                call(caller, method, uri, body.clone()).await.0,
                expected,
                "{who} {method} {uri}"
            );
        }
    }
    // Nothing happened to the account.
    assert_eq!(
        login_status(&t, "test@exemple.fr", "mot de passe test").await,
        StatusCode::OK
    );
    // The admin's session works.
    assert_eq!(
        call(&admin, "GET", "/admin/users", None).await.0,
        StatusCode::OK
    );
    // `/auth/me` tells the frontend who is an admin.
    let (_, me) = call(&admin, "GET", "/auth/me", None).await;
    assert_eq!(me["is_admin"], true);
    let (_, me) = call(&t, "GET", "/auth/me", None).await;
    assert_eq!(me["is_admin"], false);
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_list_shows_accounts_and_nothing_else(pool: PgPool) {
    let (t, admin, _) = with_admin(&pool).await;
    call(
        &t,
        "PATCH",
        "/auth/me",
        Some(json!({ "first_name": "Marie" })),
    )
    .await;
    assert_eq!(
        login_status(&t, "test@exemple.fr", "mot de passe test").await,
        StatusCode::OK
    );
    let (st, list) = call(&admin, "GET", "/admin/users", None).await;
    assert_eq!(st, StatusCode::OK);
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2);
    let allowed = [
        "id",
        "email",
        "created_at",
        "last_login_at",
        "state",
        "role",
    ];
    for a in list {
        let mut keys: Vec<&str> = a.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        keys.sort();
        let mut expected = allowed.to_vec();
        expected.sort();
        assert_eq!(keys, expected, "{a}");
    }
    let user = list
        .iter()
        .find(|a| a["email"] == "test@exemple.fr")
        .unwrap();
    assert_eq!(
        (user["state"].as_str(), user["role"].as_str()),
        (Some("active"), Some("user"))
    );
    assert!(user["last_login_at"].is_string(), "last login recorded");
    let me = list.iter().find(|a| a["email"] == ADMIN).unwrap();
    assert_eq!(me["role"], "admin");
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_reset_forces_a_new_password(pool: PgPool) {
    let (t, admin, id) = with_admin(&pool).await;
    let old_session = as_session(
        &t,
        session_cookie(&t, "test@exemple.fr", "mot de passe test").await,
    );
    let (st, r) = call(
        &admin,
        "POST",
        &format!("/admin/users/{id}/reset-password"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(r.as_object().unwrap().len(), 1, "{r}");
    let temp = r["password"].as_str().unwrap().to_string();

    // Old password, sessions and tokens: gone.
    assert_eq!(
        login_status(&t, "test@exemple.fr", "mot de passe test").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&old_session, "GET", "/auth/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&t, "GET", "/auth/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );

    // The temporary password logs in, but only to change it.
    let s = as_session(&t, session_cookie(&t, "test@exemple.fr", &temp).await);
    let (st, me) = call(&s, "GET", "/auth/me", None).await;
    assert_eq!(
        (st, me["must_change_password"].as_bool()),
        (StatusCode::OK, Some(true))
    );
    let (st, e) = call(&s, "GET", "/meals?day=2026-11-28", None).await;
    assert_eq!(
        (st, e["must_change_password"].as_bool()),
        (StatusCode::FORBIDDEN, Some(true))
    );
    assert_eq!(
        call(&s, "POST", "/tokens", Some(json!({ "name": "x" })))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    // Not even the MCP with a token created by the CLI meanwhile.
    let (_, cli_secret) = pantrium_core::auth::create_token(&pool, id, "cli")
        .await
        .unwrap();
    let cli = T {
        router: t.router.clone(),
        auth: Some(format!("Bearer {cli_secret}")),
        cookie: None,
    };
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } } });
    assert_eq!(
        call(&cli, "POST", "/mcp", Some(init.clone())).await.0,
        StatusCode::FORBIDDEN
    );
    let (st, _) = call(
        &s,
        "POST",
        "/auth/password",
        Some(json!({ "current": temp, "new": "ma toute nouvelle phrase" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, meals) = call(&s, "GET", "/meals?day=2026-11-28", None).await;
    assert_eq!(
        (st, meals.as_array().map(|m| m.len())),
        (StatusCode::OK, Some(1))
    );
    assert_eq!(
        call(&cli, "POST", "/mcp", Some(init)).await.0,
        StatusCode::OK
    );
    // The admin cannot reset their own password here.
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(ADMIN)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            &admin,
            "POST",
            &format!("/admin/users/{admin_id}/reset-password"),
            None
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_disable_then_enable(pool: PgPool) {
    let (t, admin, id) = with_admin(&pool).await;
    let session = as_session(
        &t,
        session_cookie(&t, "test@exemple.fr", "mot de passe test").await,
    );
    let (st, a) = call(&admin, "POST", &format!("/admin/users/{id}/disable"), None).await;
    assert_eq!(
        (st, a["state"].as_str()),
        (StatusCode::OK, Some("disabled"))
    );
    assert_eq!(
        login_status(&t, "test@exemple.fr", "mot de passe test").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&session, "GET", "/auth/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&t, "GET", "/auth/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );

    let (st, a) = call(&admin, "POST", &format!("/admin/users/{id}/enable"), None).await;
    assert_eq!((st, a["state"].as_str()), (StatusCode::OK, Some("active")));
    // Session and token work again; the data is intact.
    assert_eq!(
        call(&session, "GET", "/auth/me", None).await.0,
        StatusCode::OK
    );
    let (st, meals) = call(&t, "GET", "/meals?day=2026-11-28", None).await;
    assert_eq!(
        (st, meals.as_array().map(|m| m.len())),
        (StatusCode::OK, Some(1))
    );
    assert_eq!(
        login_status(&t, "test@exemple.fr", "mot de passe test").await,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_anonymize_keeps_nothing_identifying(pool: PgPool) {
    let (t, admin, id) = with_admin(&pool).await;
    call(
        &t,
        "PATCH",
        "/auth/me",
        Some(json!({ "first_name": "Marie", "last_name": "Durand" })),
    )
    .await;
    sqlx::query("INSERT INTO profiles (user_id, answers) VALUES ($1, '{}')")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (st, a) = call(
        &admin,
        "POST",
        &format!("/admin/users/{id}/anonymize"),
        None,
    )
    .await;
    assert_eq!(
        (st, a["state"].as_str()),
        (StatusCode::OK, Some("anonymized"))
    );
    assert_eq!(a["email"], format!("anonyme-{id}@invalid"));

    let row: (String, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT email, first_name, last_name, password_hash FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, (format!("anonyme-{id}@invalid"), None, None, None));
    for table in ["profiles", "sessions", "api_tokens"] {
        let n: i64 =
            sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE user_id = $1"))
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    // The nutrition data stays, detached.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM meals WHERE user_id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        login_status(&t, "test@exemple.fr", "mot de passe test").await,
        StatusCode::UNAUTHORIZED
    );
    // Irreversible: no enabling, no second anonymisation, no reset.
    for action in ["enable", "anonymize", "reset-password"] {
        assert_eq!(
            call(&admin, "POST", &format!("/admin/users/{id}/{action}"), None)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{action}"
        );
    }
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_delete_removes_everything(pool: PgPool) {
    let (_t, admin, id) = with_admin(&pool).await;
    let uri = format!("/admin/users/{id}");
    assert_eq!(
        call(
            &admin,
            "DELETE",
            &uri,
            Some(json!({ "email": "autre@exemple.fr" }))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &admin,
            "DELETE",
            &uri,
            Some(json!({ "email": " Test@Exemple.fr " }))
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.columns
         WHERE column_name = 'user_id' AND table_schema = 'public'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(tables.len() >= 8, "{tables:?}");
    for table in tables {
        let n: i64 =
            sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE user_id = $1"))
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    assert_eq!(
        call(
            &admin,
            "DELETE",
            &uri,
            Some(json!({ "email": "test@exemple.fr" }))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn admin_guards_on_oneself_and_the_last_admin(pool: PgPool) {
    let (_t, admin, _) = with_admin(&pool).await;
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(ADMIN)
        .fetch_one(&pool)
        .await
        .unwrap();
    for action in ["disable", "anonymize"] {
        assert_eq!(
            call(
                &admin,
                "POST",
                &format!("/admin/users/{admin_id}/{action}"),
                None
            )
            .await
            .0,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{action}"
        );
    }
    assert_eq!(
        call(
            &admin,
            "DELETE",
            &format!("/admin/users/{admin_id}"),
            Some(json!({ "email": ADMIN }))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    // The last active admin cannot be taken out, whoever asks (core level).
    let someone = Uuid::new_v4();
    for r in [
        pantrium_core::admin::disable(&pool, someone, admin_id)
            .await
            .map(|_| ()),
        pantrium_core::admin::anonymize(&pool, someone, admin_id)
            .await
            .map(|_| ()),
        pantrium_core::admin::delete(&pool, someone, admin_id, ADMIN).await,
    ] {
        assert!(
            matches!(r, Err(pantrium_core::Error::Validation(ref m)) if m.contains("au moins un administrateur")),
            "{r:?}"
        );
    }
    // With a second active admin, one of them can be disabled by the other.
    pantrium_core::auth::set_password(&pool, "second@exemple.fr", "une autre phrase longue")
        .await
        .unwrap();
    pantrium_core::admin::set_admin(&pool, "second@exemple.fr")
        .await
        .unwrap();
    let second: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'second@exemple.fr'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (st, a) = call(
        &admin,
        "POST",
        &format!("/admin/users/{second}/disable"),
        None,
    )
    .await;
    assert_eq!(
        (st, a["state"].as_str()),
        (StatusCode::OK, Some("disabled"))
    );
    // ...but then the remaining one is the last active admin again.
    assert!(pantrium_core::admin::disable(&pool, second, admin_id)
        .await
        .is_err());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn foods_search(pool: PgPool) {
    pantrium_core::foods::ciqual::load(
        &pool,
        "# source: Test\n1\tŒuf, cru\toeufs\t140\t12,5\t0,5\t10\n",
    )
    .await
    .unwrap();
    let t = app(pool).await;
    let (st, r) = call(&t, "GET", "/foods?q=oeuf", None).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["source"], "Test");
    assert_eq!(r["foods"][0]["name"], "Œuf, cru");
    assert_eq!(r["foods"][0]["group"], "oeufs");
    assert_eq!(r["foods"][0]["protein"], 12.5);

    assert_eq!(r["own"], json!([]));
    // The user's own foods come with the reference ones.
    call(&t, "POST", "/foods/mine", Some(json!({ "name": "Œufs de caille", "unit": "piece", "kcal": 14, "protein": 1.2, "carbs": 0, "fat": 1 }))).await;
    let (_, r) = call(&t, "GET", "/foods?q=oeuf", None).await;
    assert_eq!(r["own"][0]["name"], "Œufs de caille");
    assert_eq!(r["foods"][0]["name"], "Œuf, cru");
    let (_, mine) = call(&t, "GET", "/foods/mine", None).await;
    assert_eq!(mine.as_array().unwrap().len(), 1);

    // A line copied from a reference food, by piece.
    let body = json!({ "name": "Œufs", "portions": 1, "items": [{ "food_id": 1, "unit": "piece", "piece_grams": 50, "quantity": 2 }] });
    let (st, recipe) = call(&t, "POST", "/recipes", Some(body)).await;
    assert_eq!(st, StatusCode::CREATED, "{recipe}");
    let line = &recipe["items"][0];
    assert_eq!(
        (
            line["per_unit"]["kcal"].clone(),
            line["piece_grams"].clone()
        ),
        (json!(70.0), json!(50.0))
    );
    assert_eq!(line["food"]["name"], "Œuf, cru");
    let (st, one) = call(&t, "GET", "/foods/1", None).await;
    assert_eq!((st, one["kcal"].clone()), (StatusCode::OK, json!(140.0)));
    assert_eq!(
        call(&t, "GET", "/foods/9", None).await.0,
        StatusCode::NOT_FOUND
    );
    // The old ingredient routes are gone.
    assert_eq!(
        call(&t, "GET", "/ingredients", None).await.0,
        StatusCode::NOT_FOUND
    );
    let anon = T { auth: None, ..t };
    assert_eq!(
        call(&anon, "GET", "/foods?q=oeuf", None).await.0,
        StatusCode::UNAUTHORIZED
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
