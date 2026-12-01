use postmin_api::{app, db, rate::Limiter, AppState, Config};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,postmin_api=debug".into()),
        )
        .init();

    let db_url = std::env::var("POSTMIN_DB").unwrap_or_else(|_| "sqlite://postmin.db".into());
    let database = db::connect(&db_url).await?;
    tracing::info!("database ready: {db_url}");

    let cfg = Arc::new(Config::from_env());
    if cfg.allow_private {
        tracing::warn!("POSTMIN_ALLOW_PRIVATE is on: loopback/private targets are reachable");
    }
    let state = AppState {
        client: Arc::new(postmin_proxy::Client::build(
            cfg.allow_private,
            cfg.allow_loopback,
            cfg.allow_hosts.clone(),
        )?),
        limiter: Arc::new(Limiter::new(60, 30)),
        cfg: cfg.clone(),
        db: database,
        secrets: Arc::new(load_secret_key(&db_url)?),
    };

    let addr = std::env::var("POSTMIN_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(
        "postmin-api listening on http://{addr} (allow_private={})",
        cfg.allow_private
    );
    axum::serve(
        listener,
        app(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}

/// `POSTMIN_SECRET_KEY` (base64, 32 byte) kalau ada; kalau tidak, file `<db>.key`
/// dibuat sekali dengan mode 0600. Menghapus file itu berarti kehilangan secret,
/// bukan kehilangan aplikasi.
fn load_secret_key(db_url: &str) -> Result<postmin_core::SecretKey, Box<dyn std::error::Error>> {
    if let Some(k) = postmin_core::SecretKey::from_env("POSTMIN_SECRET_KEY") {
        return Ok(k?);
    }
    let path = std::env::var("POSTMIN_SECRET_KEY_FILE").unwrap_or_else(|_| {
        let base = db_url
            .trim_start_matches("sqlite://")
            .trim_start_matches("sqlite:");
        format!("{base}.key")
    });
    let key = postmin_core::SecretKey::load_or_create(std::path::Path::new(&path))?;
    tracing::info!("secret key loaded from {path}");
    Ok(key)
}
