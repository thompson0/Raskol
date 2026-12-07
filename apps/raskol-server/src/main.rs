use std::sync::Arc;

use anyhow::Context;
use raskol_api::{AppState, build_router};
use raskol_auth::{AccessTokenIssuer, AuthKeys, AuthService, MfaRuntime, PasswordHasher};
use raskol_cache::CacheClient;
use raskol_config::AppConfig;
use tokio::net::TcpListener;
use tokio::signal;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Arc::new(AppConfig::load().context("failed to load configuration")?);

    let _obs_guard = raskol_obs::init_tracing(
        "raskol-server",
        &config.observability.log_level,
        config.observability.json_logs,
        config.observability.otlp_endpoint.as_deref(),
    )
    .context("failed to initialize tracing")?;

    let metrics = raskol_obs::init_metrics().context("failed to initialize metrics")?;

    let db = match &config.database.app_url {
        Some(url) => Some(
            raskol_store::connect_pool(url, config.database.max_connections)
                .await
                .context("failed to connect to PostgreSQL")?,
        ),
        None => {
            tracing::warn!("RASKOL_APP_DATABASE_URL not set; running without PostgreSQL pool");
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

    let auth = build_auth_service(&config, cache.as_ref())
        .await
        .context("failed to initialize auth service")?
        .map(Arc::new);

    let bind_addr = config.bind_addr();
    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("failed to bind TCP listener on {bind_addr}"))?;

    tracing::info!(
        addr = %bind_addr,
        region = %config.server.region,
        "raskol-server listening"
    );

    let state = AppState {
        config,
        db,
        auth,
        cache,
        gateway: raskol_gateway::GatewayHub::default(),
        rooms: Arc::new(std::sync::RwLock::new(
            raskol_sfu::manager::RoomManager::new(),
        )),
        metrics,
    };

    axum::serve(
        listener,
        build_router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("HTTP server exited with error")?;

    Ok(())
}

async fn build_auth_service(
    config: &AppConfig,
    cache: Option<&CacheClient>,
) -> anyhow::Result<Option<AuthService>> {
    let (Some(private), Some(public)) = (
        config.auth.jwt_private_key_path.as_ref(),
        config.auth.jwt_public_key_path.as_ref(),
    ) else {
        tracing::warn!("JWT key paths not set; auth endpoints disabled");
        return Ok(None);
    };

    let Some(auth_url) = config.database.auth_url.as_ref() else {
        tracing::warn!("RASKOL_AUTH_DATABASE_URL not set; auth endpoints disabled");
        return Ok(None);
    };

    let keys = AuthKeys::from_files(private, public, config.auth.jwt_kid.clone())
        .context("failed to load JWT key material")?;
    let issuer = AccessTokenIssuer::new(
        keys,
        config.auth.issuer.clone(),
        config.auth.audience.clone(),
        config.auth.access_ttl_secs,
    )
    .context("failed to build access-token issuer")?;
    let passwords = PasswordHasher::new().context("failed to build password hasher")?;
    let auth_db = raskol_store::connect_pool(auth_url, config.database.max_connections)
        .await
        .context("failed to connect to the auth database")?;

    let mfa = match (&config.mfa.encryption_key, cache) {
        (Some(key), Some(cache)) => Some(
            MfaRuntime::from_base64_key(
                cache.clone(),
                key,
                config.mfa.key_id.clone(),
                config.mfa.issuer.clone(),
                config.mfa.challenge_ttl_secs,
                config.mfa.max_attempts,
            )
            .context("failed to build MFA runtime")?,
        ),
        _ => {
            tracing::warn!("MFA encryption key or Redis missing; MFA endpoints disabled");
            None
        }
    };

    let mut service = AuthService::new(auth_db, passwords, issuer, config.auth.refresh_ttl_secs)
        .context("failed to build auth service")?;
    if let Some(cache) = cache {
        service = service.with_cache(cache.clone());
    }
    if let Some(mfa) = mfa {
        service = service.with_mfa(mfa);
    }
    match config.mail.smtp_url.as_deref() {
        Some(url) => {
            let mailer = raskol_mail::SmtpMailer::from_url(url, &config.mail.from)
                .context("failed to build the SMTP mailer")?;
            service = service.with_mailer(Arc::new(mailer), config.mail.link_base.clone());
        }
        None => tracing::warn!("RASKOL_MAIL_SMTP_URL not set; e-mail delivery disabled"),
    }

    Ok(Some(service))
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
