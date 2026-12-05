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
