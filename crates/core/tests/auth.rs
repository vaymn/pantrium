use pantrium_core::{auth, Error};
use sqlx::PgPool;

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn password_login_and_sessions(pool: PgPool) {
    assert!(matches!(
        auth::set_password(&pool, "moi", "court").await,
        Err(Error::Validation(_))
    ));
    let id = auth::set_password(&pool, "moi", "un mot de passe")
        .await
        .unwrap();

    assert!(auth::login(&pool, "moi", "mauvais mdp")
        .await
        .unwrap()
        .is_none());
    assert!(auth::login(&pool, "inconnu", "un mot de passe")
        .await
        .unwrap()
        .is_none());
    let s = auth::login(&pool, "moi", "un mot de passe")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(s.user.id, id);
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
    let s = auth::login(&pool, "moi", "un mot de passe")
        .await
        .unwrap()
        .unwrap();
    auth::set_password(&pool, "moi", "nouveau mot de passe")
        .await
        .unwrap();
    assert!(auth::session_user(&pool, &s.token).await.unwrap().is_none());
}

#[sqlx::test(migrator = "pantrium_core::MIGRATOR")]
async fn api_tokens(pool: PgPool) {
    let a = auth::set_password(&pool, "a", "mot de passe a")
        .await
        .unwrap();
    let b = auth::set_password(&pool, "b", "mot de passe b")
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
