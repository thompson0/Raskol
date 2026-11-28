//! HTTP API router, OpenAPI specification, and RFC 9457 `problem+json` error mapping.

pub mod auth;
pub mod error;
pub mod openapi;
pub mod routes;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use drocsid_auth::AuthService;
use drocsid_cache::CacheClient;
use drocsid_config::AppConfig;
use drocsid_obs::{TRACE_ID_HEADER, UuidV7MakeRequestId};
use drocsid_store::DatabaseConnection;
use metrics_exporter_prometheus::PrometheusHandle;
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
    pub metrics: PrometheusHandle,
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
        .route("/v1/users/@me", get(auth::me))
        .with_state(state)
        .layer(PropagateRequestIdLayer::new(TRACE_ID_HEADER.clone()))
        .layer(trace_layer)
        .layer(SetRequestIdLayer::new(
            TRACE_ID_HEADER.clone(),
            UuidV7MakeRequestId,
        ))
}
