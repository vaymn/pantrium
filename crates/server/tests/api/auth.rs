//! Authentication, sessions, signup, password, tokens, SPA fallback.

use super::*;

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
