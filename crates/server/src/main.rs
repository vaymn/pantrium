use std::io::BufRead;

use pantrium_server::{app, AppState};

const USAGE: &str = "usage:
  pantrium-server                              run the server
  pantrium-server set-password <email>         create the user if needed and set its password (read from stdin)
  pantrium-server set-admin <email>            make an existing account an administrator (/admin)
  pantrium-server set-email <old> <new>        change a user's login address
  pantrium-server create-token <email> <name>  create an API token (printed once)";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                // Its start-up chatter is at `info`; its errors still show.
                .add_directive("tokio_cron_scheduler=warn".parse()?),
        )
        // stdout is reserved for command output (e.g. the token printed by create-token).
        .with_writer(std::io::stderr)
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let pool = pantrium_core::connect(&database_url).await?;
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => serve(pool).await,
        ["set-password", user] => {
            eprintln!("Mot de passe pour {user} (puis Entrée) :");
            let mut password = String::new();
            std::io::stdin().lock().read_line(&mut password)?;
            let r = pantrium_core::auth::set_password(
                &pool,
                user,
                password.trim_end_matches(['\r', '\n']),
            )
            .await;
            if matches!(r, Err(pantrium_core::Error::Validation(_))) && !user.contains('@') {
                eprintln!(
                    "« {user} » n'est pas une adresse : renomme d'abord le compte avec `pantrium-server set-email {user} <adresse>`."
                );
            }
            r?;
            eprintln!("Mot de passe enregistré.");
            Ok(())
        }
        ["set-admin", email] => {
            pantrium_core::admin::set_admin(&pool, email).await?;
            eprintln!("{email} est administrateur.");
            Ok(())
        }
        ["set-email", old, new] => {
            pantrium_core::auth::set_email(&pool, old, new)
                .await
                .map_err(|e| match e {
                    pantrium_core::Error::NotFound => anyhow::anyhow!("unknown user {old}"),
                    e => e.into(),
                })?;
            eprintln!("Adresse enregistrée.");
            Ok(())
        }
        ["create-token", user, name] => {
            // Trimmed and lowercased like a login, without the address check: older accounts
            // whose login is not an address can still get a token.
            let id = pantrium_core::users::find(&pool, &user.trim().to_lowercase())
                .await?
                .ok_or_else(|| anyhow::anyhow!("unknown user {user}"))?;
            let (_, secret) = pantrium_core::auth::create_token(&pool, id, name).await?;
            println!("{secret}");
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

async fn serve(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let bind = std::env::var("PANTRIUM_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let static_dir =
        std::env::var("PANTRIUM_STATIC_DIR").unwrap_or_else(|_| "frontend/dist".into());
    let secure_cookie = std::env::var("PANTRIUM_SECURE_COOKIE")
        .map(|v| v != "false")
        .unwrap_or(true);
    let trust_proxy = std::env::var("PANTRIUM_TRUST_PROXY").is_ok_and(|v| v == "true");
    let allowed_hosts = std::env::var("PANTRIUM_ALLOWED_HOSTS")
        .unwrap_or_else(|_| "localhost,127.0.0.1".into())
        .split(',')
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .collect::<Vec<_>>();
    // An empty list would make the MCP endpoint accept any Host (no DNS rebinding protection).
    anyhow::ensure!(
        !allowed_hosts.is_empty(),
        "PANTRIUM_ALLOWED_HOSTS must list at least one host"
    );
    let state = AppState {
        pool,
        tz: pantrium_core::clock::tz_from_env()?,
        secure_cookie,
        trust_proxy,
        allowed_hosts,
        login_limiter: Default::default(),
        signup: std::env::var("PANTRIUM_SIGNUP").map_or(true, |v| v != "false"),
        signup_limiter: Default::default(),
    };

    let jobs_pool = state.pool.clone();
    let app = app(state, Some(&static_dir)).layer(tower_http::trace::TraceLayer::new_for_http());
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on {bind}");
    // Once the port is ours: a second server started by mistake stops before running any job.
    pantrium_server::jobs::start(jobs_pool).await?;
    // The peer address feeds the login throttling (auth::client_ip).
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
