use pantrium_core::{auth, Error};
use sqlx::PgPool;

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn password_login_and_sessions(pool: PgPool) {
    assert!(matches!(
        auth::set_password(&pool, "moi@exemple.fr", "court").await,
        Err(Error::Validation(_))
    ));
    let id = auth::set_password(&pool, "moi@exemple.fr", "un mot de passe")
        .await
        .unwrap();

    assert!(auth::login(&pool, "moi@exemple.fr", "mauvais mdp")
        .await
        .unwrap()
        .is_none());
    assert!(auth::login(&pool, "inconnu@exemple.fr", "un mot de passe")
        .await
        .unwrap()
        .is_none());
    let s = auth::login(&pool, "moi@exemple.fr", "un mot de passe")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(s.user.id, id);
    // The address is matched regardless of case and surrounding spaces.
    let s2 = auth::login(&pool, "  Moi@Exemple.FR ", "un mot de passe")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((s2.user.id, s2.user.email.as_str()), (id, "moi@exemple.fr"));
    assert_eq!(
        auth::session_user(&pool, &s.token)
            .await
            .unwrap()
            .unwrap()
            .id,
        id
    );
    assert!(auth::session_user(&pool, "nimporte")
        .await
        .unwrap()
        .is_none());

    auth::logout(&pool, &s.token).await.unwrap();
    assert!(auth::session_user(&pool, &s.token).await.unwrap().is_none());

    // Changing the password ends sessions.
    let s = auth::login(&pool, "moi@exemple.fr", "un mot de passe")
        .await
        .unwrap()
        .unwrap();
    auth::set_password(&pool, "moi@exemple.fr", "nouveau mot de passe")
        .await
        .unwrap();
    assert!(auth::session_user(&pool, &s.token).await.unwrap().is_none());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn api_tokens(pool: PgPool) {
    let a = auth::set_password(&pool, "a@exemple.fr", "mot de passe a")
        .await
        .unwrap();
    let b = auth::set_password(&pool, "b@exemple.fr", "mot de passe b")
        .await
        .unwrap();
    let (t, secret) = auth::create_token(&pool, a, "Claude Code").await.unwrap();
    assert!(secret.starts_with(auth::TOKEN_PREFIX));

    let u = auth::token_user(&pool, &secret).await.unwrap().unwrap();
    assert_eq!(u.id, a);
    assert!(auth::list_tokens(&pool, a).await.unwrap()[0]
        .last_used_at
        .is_some());
    assert!(auth::token_user(&pool, "pnt_faux").await.unwrap().is_none());

    assert!(matches!(
        auth::revoke_token(&pool, b, t.id).await,
        Err(Error::NotFound)
    ));
    auth::revoke_token(&pool, a, t.id).await.unwrap();
    assert!(auth::token_user(&pool, &secret).await.unwrap().is_none());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn login_is_an_email_address(pool: PgPool) {
    // Not an address: refused, whatever the password.
    assert!(matches!(
        auth::set_password(&pool, "moi", "un mot de passe").await,
        Err(Error::Validation(_))
    ));
    // Same account whatever the case.
    let a = auth::set_password(&pool, "Moi@Exemple.fr", "un mot de passe")
        .await
        .unwrap();
    let b = auth::set_password(&pool, "moi@exemple.fr", "autre mot de passe")
        .await
        .unwrap();
    assert_eq!(a, b);

    // set_email: renames, validates, refuses a taken address, 404 for an unknown one.
    auth::set_password(&pool, "autre@exemple.fr", "un mot de passe")
        .await
        .unwrap();
    assert!(matches!(
        auth::set_email(&pool, "moi@exemple.fr", "pas une adresse").await,
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        auth::set_email(&pool, "moi@exemple.fr", "AUTRE@exemple.fr").await,
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        auth::set_email(&pool, "personne@exemple.fr", "x@exemple.fr").await,
        Err(Error::NotFound)
    ));
    auth::set_email(&pool, "MOI@exemple.fr", " Nouveau@Exemple.fr ")
        .await
        .unwrap();
    let s = auth::login(&pool, "nouveau@exemple.fr", "autre mot de passe")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(s.user.id, a);
}

#[test]
fn email_format() {
    for ok in [
        "a@b.fr",
        "prenom.nom+tag@sous.domaine.example",
        "  Moi@Exemple.FR ",
        "x_y-z@mail-server.co.uk",
        "x@xn--e1afmkfd.xn--p1ai",
        "x@пример.рф",
    ] {
        assert!(auth::normalize_email(ok).is_ok(), "{ok}");
    }
    assert_eq!(
        auth::normalize_email("  Moi@Exemple.FR ").unwrap(),
        "moi@exemple.fr"
    );
    let long_local = format!("{}@exemple.fr", "a".repeat(65));
    let long_all = format!("a@{}.fr", "b".repeat(260));
    for bad in [
        "",
        "moi",
        "@exemple.fr",
        "moi@",
        "moi@exemple",
        "moi@@exemple.fr",
        "moi@exe@mple.fr",
        "moi @exemple.fr",
        "moi@exemple..fr",
        "moi@.exemple.fr",
        "moi@-exemple.fr",
        "moi@exemple.f",
        "moi@exemple.123",
        "moi\u{0}@exemple.fr",
        long_local.as_str(),
        long_all.as_str(),
    ] {
        assert!(auth::normalize_email(bad).is_err(), "{bad:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn migration_renames_name_to_normalised_email(pool: PgPool) {
    use sqlx::migrate::Migrate;
    let mut conn = pool.acquire().await.unwrap();
    conn.ensure_migrations_table().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version < 10) {
        conn.apply(m).await.unwrap();
    }
    sqlx::query("INSERT INTO users (name) VALUES (' Moi@Exemple.fr '), ('default')")
        .execute(&mut *conn)
        .await
        .unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version >= 10) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    let emails: Vec<String> = sqlx::query_scalar("SELECT email FROM users ORDER BY email")
        .fetch_all(&pool)
        .await
        .unwrap();
    // Normalised; a value that is not an address is kept (renamed with `set-email`).
    assert_eq!(emails, ["default", "moi@exemple.fr"]);
    // Unique, regardless of case even for a caller that does not normalise.
    for dup in ["moi@exemple.fr", "MOI@exemple.fr"] {
        let r = sqlx::query("INSERT INTO users (email) VALUES ($1)")
            .bind(dup)
            .execute(&pool)
            .await;
        assert!(r.is_err(), "{dup}");
    }
}

#[sqlx::test(migrations = false)]
async fn migration_keeps_logins_that_would_collide(pool: PgPool) {
    use sqlx::migrate::Migrate;
    let mut conn = pool.acquire().await.unwrap();
    conn.ensure_migrations_table().await.unwrap();
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version < 10) {
        conn.apply(m).await.unwrap();
    }
    sqlx::query("INSERT INTO users (name) VALUES ('Bob'), ('bob'), (' Alice ')")
        .execute(&mut *conn)
        .await
        .unwrap();
    // Does not abort: colliding names stay as they are, the others are normalised.
    for m in pantrium_core::MIGRATOR.iter().filter(|m| m.version >= 10) {
        conn.apply(m).await.unwrap();
    }
    drop(conn);
    let emails: Vec<String> = sqlx::query_scalar("SELECT email FROM users ORDER BY email")
        .fetch_all(&pool)
        .await
        .unwrap();
    let mut emails = emails;
    emails.sort();
    assert_eq!(emails, ["Bob", "alice", "bob"]);
}

#[test]
fn password_rules() {
    let email = "marie.durand@exemple.fr";
    assert!(auth::check_password("une phrase assez longue", email).is_ok());
    // Length: 10 to 128 characters (counted as characters, not bytes).
    assert!(auth::check_password("123456789", email).is_err());
    assert!(auth::check_password("ç€ù§ëïôÿæœ", email).is_ok());
    // No repeating pattern, so only the length decides.
    let long = |n: usize| -> String {
        (0..n)
            .map(|i| char::from(b'!' + ((i * 7 + i / 13) % 94) as u8))
            .collect()
    };
    assert!(auth::check_password(&long(128), email).is_ok());
    assert!(auth::check_password(&long(129), email).is_err());
    // Easy to guess (zxcvbn): common passwords whatever the case, keyboard walks, a word plus
    // digits, a variation of the address.
    for weak in [
        "1234567890",
        "qwertyuiop",
        "QwertyUiop",
        "basketball",
        "azerty1234",
        "default1234",
        "marie.durand2024",
    ] {
        assert!(auth::check_password(weak, email).is_err(), "{weak}");
    }
    // Not the address, nor its local part.
    assert!(auth::check_password("Marie.Durand@exemple.fr", email).is_err());
    assert!(auth::check_password("marie.durand", email).is_err());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn signup_creates_an_isolated_account_and_logs_in(pool: PgPool) {
    use pantrium_core::{goals, meals};
    let new = |email: &str, password: &str| auth::NewAccount {
        email: email.into(),
        password: password.into(),
        first_name: Some("  Marie ".into()),
        last_name: Some("".into()),
    };
    let s = auth::signup(
        &pool,
        &new(" Marie@Exemple.fr", "une phrase assez longue")
            .validate()
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(s.user.email, "marie@exemple.fr");
    // Logged in straight away.
    assert_eq!(
        auth::session_user(&pool, &s.token)
            .await
            .unwrap()
            .unwrap()
            .id,
        s.user.id
    );
    // Names trimmed, empty = none.
    let names: (Option<String>, Option<String>) =
        sqlx::query_as("SELECT first_name, last_name FROM users WHERE id = $1")
            .bind(s.user.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(names, (Some("Marie".into()), None));
    // Default goals, no data.
    assert_eq!(goals::get(&pool, s.user.id).await.unwrap().kcal, 2200.0);
    let other = auth::set_password(&pool, "autre@exemple.fr", "un mot de passe")
        .await
        .unwrap();
    let today = chrono::Local::now().date_naive();
    meals::create(
        &pool,
        other,
        serde_json::from_value(serde_json::json!({
            "day": today, "slot": "lunch", "name": "Soupe", "kcal": 100, "protein": 1, "carbs": 1, "fat": 1
        }))
        .unwrap(),
    )
    .await
    .unwrap();
    assert!(meals::list_day(&pool, s.user.id, today)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(meals::list_day(&pool, other, today).await.unwrap().len(), 1);

    // The same address, whatever the case: conflict, nothing created.
    assert!(matches!(
        auth::signup(
            &pool,
            &new("MARIE@exemple.fr", "une autre phrase longue")
                .validate()
                .unwrap()
        )
        .await,
        Err(Error::Conflict(_))
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
    // Invalid address, weak password, too long name.
    for (email, password) in [
        ("pas une adresse", "une phrase assez longue"),
        ("x@exemple.fr", "court"),
        ("x@exemple.fr", "qwertyuiop"),
        ("x@exemple.fr", "x@exemple.fr"),
    ] {
        assert!(
            matches!(new(email, password).validate(), Err(Error::Validation(_))),
            "{email} / {password}"
        );
    }
    let mut long = new("y@exemple.fr", "une phrase assez longue");
    long.first_name = Some("a".repeat(81));
    assert!(matches!(long.validate(), Err(Error::Validation(_))));
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn expired_sessions_are_refused_then_purged(pool: PgPool) {
    auth::set_password(&pool, "moi@exemple.fr", "un mot de passe")
        .await
        .unwrap();
    let login = || async {
        auth::login(&pool, "moi@exemple.fr", "un mot de passe")
            .await
            .unwrap()
            .unwrap()
            .token
    };
    let old = login().await;
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let valid = login().await;
    let count = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    // Still stored (logging in does not purge), but refused.
    assert_eq!(count().await, 2);
    assert!(auth::session_user(&pool, &old).await.unwrap().is_none());

    // Two purges at once: the row is deleted, and counted, once.
    let (a, b) = tokio::join!(auth::purge_sessions(&pool), auth::purge_sessions(&pool));
    assert_eq!(a.unwrap() + b.unwrap(), 1);
    assert_eq!(count().await, 1);
    assert!(auth::session_user(&pool, &valid).await.unwrap().is_some());
}
