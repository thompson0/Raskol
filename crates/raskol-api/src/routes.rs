use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use raskol_protocol::{
    DependencyCheckStatus, HealthResponse, PROTOCOL_VERSION, ReadyChecks, ReadyResponse,
    VersionResponse,
};
use utoipa::OpenApi;

use crate::{ApiDoc, AppState};

/// Liveness probe (`GET /healthz`).
#[utoipa::path(
    get,
    path = "/healthz",
    tag = "infra",
    responses(
        (status = 200, description = "Server process is alive", body = HealthResponse)
    )
)]
pub async fn healthz() -> Json<HealthResponse> {
    metrics::counter!("raskol_http_healthz_total").increment(1);
    Json(HealthResponse {
        status: "ok".to_owned(),
    })
}

/// Readiness probe checking PostgreSQL and Redis connectivity (`GET /readyz`).
#[utoipa::path(
    get,
    path = "/readyz",
    tag = "infra",
    responses(
        (status = 200, description = "All configured dependencies are ready", body = ReadyResponse),
        (status = 503, description = "One or more dependencies are unavailable", body = ReadyResponse)
    )
)]
pub async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    let pg_status = match &state.db {
        Some(db) => match raskol_store::health_check(db).await {
            Ok(()) => DependencyCheckStatus::Ok,
            Err(err) => {
                tracing::warn!(error = %err, "postgres readiness check failed");
                DependencyCheckStatus::Unavailable
            }
        },
        None => DependencyCheckStatus::NotConfigured,
    };

    let redis_status = match &state.cache {
        Some(cache) => match cache.ping().await {
            Ok(()) => DependencyCheckStatus::Ok,
            Err(err) => {
                tracing::warn!(error = %err, "redis readiness check failed");
                DependencyCheckStatus::Unavailable
            }
        },
        None => DependencyCheckStatus::NotConfigured,
    };

    let healthy = pg_status != DependencyCheckStatus::Unavailable
        && redis_status != DependencyCheckStatus::Unavailable;

    let status_code = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    let body = ReadyResponse {
        status: if healthy { "ready" } else { "not_ready" }.to_owned(),
        checks: ReadyChecks {
            postgres: pg_status,
            redis: redis_status,
        },
    };

    (status_code, Json(body))
}

/// Prometheus metrics scrape endpoint (`GET /metrics`).
pub async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    let body = state.metrics.render();
    (
        [(
            http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
}

/// Build and protocol version endpoint (`GET /version`).
#[utoipa::path(
    get,
    path = "/version",
    tag = "infra",
    responses(
        (status = 200, description = "Service version metadata", body = VersionResponse)
    )
)]
pub async fn version() -> Json<VersionResponse> {
    Json(VersionResponse {
        name: "raskol-server".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        git_sha: option_env!("RASKOL_GIT_SHA").unwrap_or("dev").to_owned(),
        protocol_version: PROTOCOL_VERSION,
    })
}

/// OpenAPI JSON schema endpoint (`GET /openapi.json`).
pub async fn openapi_json() -> impl IntoResponse {
    Json(ApiDoc::openapi())
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::ConnectInfo;
    use axum::http::{Request, StatusCode};
    use raskol_config::AppConfig;
    use std::net::{Ipv4Addr, SocketAddr};
    use std::sync::Arc;
    use tower::ServiceExt;

    use super::*;
    use crate::build_router;

    fn peer() -> ConnectInfo<SocketAddr> {
        ConnectInfo(SocketAddr::from((Ipv4Addr::LOCALHOST, 40_000)))
    }

    fn test_state() -> AppState {
        let metrics = raskol_obs::init_metrics().expect("init metrics");
        AppState {
            config: Arc::new(AppConfig::default()),
            db: None,
            auth: None,
            cache: None,
            gateway: raskol_gateway::GatewayHub::default(),
            rooms: Arc::new(std::sync::RwLock::new(
                raskol_sfu::manager::RoomManager::new(),
            )),
            metrics,
        }
    }

    #[tokio::test]
    async fn healthz_and_version_and_openapi_respond_ok() {
        let app = build_router(test_state());

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(resp.headers().contains_key("x-trace-id"));

        let openapi_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/openapi.json")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(openapi_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn auth_routes_report_unavailable_without_service() {
        let app = build_router(test_state());
        let mut request = Request::builder()
            .method("POST")
            .uri("/v1/auth/login")
            .header("content-type", "application/json")
            .body(Body::from(
                r#"{"email":"alice@example.test","password":"secret"}"#,
            ))
            .expect("request");
        // `oneshot` bypasses the connection, so the peer address is injected by hand.
        request.extensions_mut().insert(peer());

        let resp = app.oneshot(request).await.expect("response");

        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
