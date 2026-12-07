//! HTTP API router, OpenAPI specification, and RFC 9457 `problem+json` error mapping.

pub mod auth;
pub mod error;
pub mod gateway;
pub mod ice;
pub mod media_ws;
pub mod mfa;
pub mod openapi;
pub mod rate_limit;
pub mod relationships;
pub mod rooms;
pub mod routes;
pub mod users;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post, put};
use metrics_exporter_prometheus::PrometheusHandle;
use raskol_auth::AuthService;
use raskol_cache::CacheClient;
use raskol_config::AppConfig;
use raskol_obs::{TRACE_ID_HEADER, UuidV7MakeRequestId};
use raskol_store::DatabaseConnection;
use tower_http::request_id::{PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;

pub use error::ApiError;
pub use openapi::ApiDoc;

/// Shared application state injected into HTTP handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: Option<DatabaseConnection>,
    pub auth: Option<Arc<AuthService>>,
    pub cache: Option<CacheClient>,
    pub gateway: raskol_gateway::GatewayHub,
    pub rooms: Arc<std::sync::RwLock<raskol_sfu::manager::RoomManager>>,
    pub metrics: PrometheusHandle,
}

/// Returns the application database pool or a 503 problem.
pub(crate) fn app_db<'a>(
    state: &'a AppState,
    trace: &str,
) -> Result<&'a DatabaseConnection, ApiError> {
    state
        .db
        .as_ref()
        .ok_or_else(|| ApiError::service_unavailable("database is not configured", trace))
}

/// Maps storage failures to a generic 500 without leaking query details.
pub(crate) fn map_store_error(_error: raskol_store::StoreError, trace: &str) -> ApiError {
    tracing::error!(trace_id = trace, "store operation failed");
    ApiError::internal(trace)
}

/// Builds the Axum router with health, readiness, metrics, version, and OpenAPI routes,
/// plus `trace_id` propagation and HTTP request tracing.
pub fn build_router(state: AppState) -> Router {
    let trace_layer =
        TraceLayer::new_for_http().make_span_with(|request: &http::Request<axum::body::Body>| {
            let trace_id = request
                .headers()
                .get(&TRACE_ID_HEADER)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("unknown");

            tracing::info_span!(
                "http_request",
                method = %request.method(),
                uri = %request.uri().path(),
                trace_id = %trace_id,
            )
        });

    Router::new()
        .route("/healthz", get(routes::healthz))
        .route("/readyz", get(routes::readyz))
        .route("/metrics", get(routes::metrics))
        .route("/version", get(routes::version))
        .route("/openapi.json", get(routes::openapi_json))
        .route("/v1/auth/register", post(auth::register))
        .route("/v1/auth/login", post(auth::login))
        .route("/v1/auth/guest", post(auth::guest))
        .route("/v1/auth/refresh", post(auth::refresh))
        .route("/v1/auth/logout", post(auth::logout))
        .route("/v1/auth/verify-email", post(auth::verify_email))
        .route(
            "/v1/auth/verify-email/request",
            post(auth::request_verification),
        )
        .route(
            "/v1/auth/password-reset",
            post(auth::request_password_reset),
        )
        .route(
            "/v1/auth/password-reset/confirm",
            post(auth::confirm_password_reset),
        )
        .route("/v1/auth/mfa/totp/enroll", post(mfa::enroll))
        .route("/v1/auth/mfa/totp/confirm", post(mfa::confirm))
        .route("/v1/auth/mfa/verify", post(mfa::verify))
        .route("/v1/auth/mfa/disable", post(mfa::disable))
        .route("/v1/auth/mfa/recovery-codes", post(mfa::recovery_codes))
        .route("/v1/users/@me", get(auth::me).patch(users::patch_me))
        .route("/v1/users/{id}", get(users::get_user))
        .route("/v1/gateway", get(gateway::gateway))
        .route("/v1/ice", get(ice::ice_servers))
        .route("/v1/rooms", post(rooms::create))
        .route("/v1/rooms/{id}", get(rooms::get_room).delete(rooms::close))
        .route("/v1/rooms/{id}/join", post(rooms::join))
        .route("/v1/ws", get(media_ws::media_socket))
        .route("/v1/relationships", get(relationships::list))
        .route(
            "/v1/relationships/{user_id}",
            put(relationships::upsert).delete(relationships::delete),
        )
        .with_state(state)
        .layer(PropagateRequestIdLayer::new(TRACE_ID_HEADER.clone()))
        .layer(trace_layer)
        .layer(SetRequestIdLayer::new(
            TRACE_ID_HEADER.clone(),
            UuidV7MakeRequestId,
        ))
}
