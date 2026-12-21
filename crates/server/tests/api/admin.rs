//! Account administration.

use super::*;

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
