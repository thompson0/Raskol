use std::sync::Arc;

use anyhow::Context;
use drocsid_api::{AppState, build_router};
use drocsid_cache::CacheClient;
use drocsid_config::AppConfig;
use tokio::net::TcpListener;
use tokio::signal;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Arc::new(AppConfig::load().context("failed to load configuration")?);

    let _obs_guard = drocsid_obs::init_tracing(
        "drocsid-server",
        &config.observability.log_level,
        config.observability.json_logs,
        config.observability.otlp_endpoint.as_deref(),
    )
    .context("failed to initialize tracing")?;

    let metrics = drocsid_obs::init_metrics().context("failed to initialize metrics")?;

    let db = match &config.database.app_url {
        Some(url) => Some(
            drocsid_store::connect_pool(url, config.database.max_connections)
                .await
                .context("failed to connect to PostgreSQL")?,
        ),
        None => {
            tracing::warn!("DROCSID_APP_DATABASE_URL not set; running without PostgreSQL pool");
            None
        }
    };

    let cache = match &config.redis.url {
        Some(url) => Some(
            CacheClient::connect(url)
                .await
                .context("failed to connect to Redis")?,
        ),
        None => {
            tracing::warn!("REDIS_URL not set; running without Redis client");
            None
        }
    };

    let bind_addr = config.bind_addr();
    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("failed to bind TCP listener on {bind_addr}"))?;

    tracing::info!(
        addr = %bind_addr,
        region = %config.server.region,
        "drocsid-server listening"
    );

    let state = AppState {
        config,
        db,
        cache,
        metrics,
    };

    axum::serve(listener, build_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("HTTP server exited with error")?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("shutdown signal received");
}
