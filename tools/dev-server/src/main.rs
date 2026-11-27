//! Drocsid contract mock: minimal REST endpoints plus the gateway WebSocket.
//!
//! This binary is a development tool. It never touches the database, holds no
//! real credentials, and intentionally implements only the subset of the
//! contract that the foundation harness exercises (`session.ready`, `ping`/`pong`,
//! `error`).

use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Router, serve};
use drocsid_api::ApiDoc;
use drocsid_obs::{TRACE_ID_HEADER, UuidV7MakeRequestId};
use drocsid_protocol::{
    DependencyCheckStatus, EmptyData, ErrorCode, HealthResponse, PROTOCOL_VERSION, ReadyChecks,
    ReadyResponse, SessionReadyData, UserSummary, VersionResponse, WsEnvelope, WsErrorData,
};
use metrics_exporter_prometheus::PrometheusHandle;
use serde_json::{Value, json};
use tower_http::cors::CorsLayer;
use tower_http::request_id::{PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use uuid::Uuid;

const MOCK_USER_ID: &str = "01933f00-0000-7000-8000-000000000010";
const MOCK_SESSION_ID: &str = "01933f00-0000-7000-8000-000000000011";
const DEFAULT_PORT: u16 = 8787;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _obs_guard =
        drocsid_obs::init_tracing("drocsid-dev-server", "info,drocsid=debug", true, None)?;
    let metrics = drocsid_obs::init_metrics()?;

    let port = std::env::var("DROCSID_MOCK_PORT")
        .ok()
        .and_then(|raw| raw.parse::<u16>().ok())
        .unwrap_or(DEFAULT_PORT);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "drocsid contract mock listening");

    serve(listener, build_router(metrics)).await?;
    Ok(())
}

/// Builds the mock router, serving the harness from `web/harness` at `/`.
fn build_router(metrics: PrometheusHandle) -> Router {
    let harness_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/harness");

    Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/version", get(version))
        .route("/metrics", get(metrics_handler))
        .route("/openapi.json", get(openapi_json))
        .route("/v1/users/@me", get(current_user))
        .route("/v1/ice", get(ice))
        .route("/v1/gateway", get(gateway))
        .fallback_service(ServeDir::new(harness_dir))
        .with_state(metrics)
        .layer(PropagateRequestIdLayer::new(TRACE_ID_HEADER.clone()))
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .layer(SetRequestIdLayer::new(
            TRACE_ID_HEADER.clone(),
            UuidV7MakeRequestId,
        ))
}

async fn healthz() -> Json<HealthResponse> {
    metrics::counter!("drocsid_mock_http_healthz_total").increment(1);
    Json(HealthResponse {
        status: "ok".to_owned(),
    })
}

async fn readyz() -> Json<ReadyResponse> {
    Json(ReadyResponse {
        status: "ready".to_owned(),
        checks: ReadyChecks {
            postgres: DependencyCheckStatus::NotConfigured,
            redis: DependencyCheckStatus::NotConfigured,
        },
    })
}

async fn version() -> Json<VersionResponse> {
    Json(VersionResponse {
        name: "drocsid-dev-server".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        git_sha: "dev".to_owned(),
        protocol_version: PROTOCOL_VERSION,
    })
}

async fn metrics_handler(State(handle): State<PrometheusHandle>) -> impl IntoResponse {
    (
        [(
            http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        handle.render(),
    )
}

async fn openapi_json() -> impl IntoResponse {
    Json(ApiDoc::openapi())
}

async fn current_user() -> Json<UserSummary> {
    Json(mock_user())
}

async fn ice() -> Json<Value> {
    Json(json!({
        "ice_servers": [
            { "urls": ["stun:127.0.0.1:3478"] },
            {
                "urls": ["turn:127.0.0.1:3478?transport=udp"],
                "username": "mock",
                "credential": "mock"
            }
        ],
        "region": "sa-east-1",
        "expires_in": 600
    }))
}

async fn gateway(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(handle_gateway)
}

async fn handle_gateway(mut socket: WebSocket) {
    let connection_id = Uuid::now_v7();
    tracing::info!(%connection_id, "gateway connection opened");

    let ready = WsEnvelope::new(
        Uuid::now_v7(),
        "session.ready",
        now_ms(),
        SessionReadyData {
            session_id: parse_uuid(MOCK_SESSION_ID),
            user: mock_user(),
        },
    );
    if send_json(&mut socket, &ready).await.is_err() {
        return;
    }

    while let Some(message) = socket.recv().await {
        let Ok(message) = message else {
            break;
        };

        match message {
            Message::Text(text) => {
                let reply = handle_text(&text);
                if send_json(&mut socket, &reply).await.is_err() {
                    break;
                }
            }
            Message::Close(_) => break,
            Message::Ping(payload) => {
                if socket.send(Message::Pong(payload)).await.is_err() {
                    break;
                }
            }
            _ => {}
        }
    }

    tracing::info!(%connection_id, "gateway connection closed");
}

/// Decodes one client envelope and builds the correlated mock reply.
fn handle_text(text: &str) -> Value {
    let parsed: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let id = parsed
        .get("id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .unwrap_or_else(Uuid::now_v7);

    match parsed.get("type").and_then(Value::as_str) {
        Some("ping") => envelope_value(WsEnvelope::new(id, "pong", now_ms(), EmptyData {})),
        Some("chat.send") => envelope_value(error_envelope(
            id,
            ErrorCode::Internal,
            "chat.send is not implemented in the mock; wire it in 008-messaging",
            false,
        )),
        Some(other) => envelope_value(error_envelope(
            id,
            ErrorCode::NotFound,
            &format!("unknown message type '{other}'"),
            false,
        )),
        None => envelope_value(error_envelope(
            id,
            ErrorCode::NotFound,
            "message is not a valid envelope",
            false,
        )),
    }
}

fn envelope_value<T: serde::Serialize>(envelope: WsEnvelope<T>) -> Value {
    serde_json::to_value(envelope).unwrap_or(Value::Null)
}

fn error_envelope(
    id: Uuid,
    code: ErrorCode,
    message: &str,
    retryable: bool,
) -> WsEnvelope<WsErrorData> {
    WsEnvelope::new(
        id,
        "error",
        now_ms(),
        WsErrorData {
            code,
            message: message.to_owned(),
            retryable,
            retry_after_ms: None,
        },
    )
}

async fn send_json<T: serde::Serialize>(
    socket: &mut WebSocket,
    value: &T,
) -> Result<(), axum::Error> {
    let payload = serde_json::to_string(value).map_err(axum::Error::new)?;
    socket.send(Message::Text(payload.into())).await
}

fn mock_user() -> UserSummary {
    UserSummary {
        id: parse_uuid(MOCK_USER_ID),
        handle: "alice".to_owned(),
        display_name: "Alice (mock)".to_owned(),
        avatar_url: None,
        is_guest: false,
    }
}

fn parse_uuid(raw: &str) -> Uuid {
    Uuid::parse_str(raw).unwrap_or_else(|_| Uuid::now_v7())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or_default()
}
