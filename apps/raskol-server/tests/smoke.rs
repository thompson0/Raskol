#![allow(clippy::expect_used)]

use std::sync::Arc;

use raskol_api::{AppState, build_router};
use raskol_config::AppConfig;
use raskol_protocol::{HealthResponse, ReadyResponse, VersionResponse};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn http_get(addr: std::net::SocketAddr, path: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connect to server");
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write req");

    let mut raw = String::new();
    stream.read_to_string(&mut raw).await.expect("read resp");

    let (head, body) = raw.split_once("\r\n\r\n").expect("http framing");
    let status_line = head.lines().next().expect("status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("numeric status");

    (status, head.to_owned(), body.to_owned())
}

#[tokio::test]
async fn server_smoke_health_ready_metrics_version_and_openapi() {
    let metrics = raskol_obs::init_metrics().expect("init metrics");
    let state = AppState {
        config: Arc::new(AppConfig::default()),
        db: None,
        auth: None,
        cache: None,
        gateway: raskol_gateway::GatewayHub::default(),
        rooms: std::sync::Arc::new(std::sync::RwLock::new(
            raskol_sfu::manager::RoomManager::new(),
        )),
        metrics,
    };

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");

    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(state)).await;
    });

    let (status, headers, body) = http_get(addr, "/healthz").await;
    assert_eq!(status, 200);
    assert!(headers.to_ascii_lowercase().contains("x-trace-id:"));
    let health: HealthResponse = serde_json::from_str(&body).expect("parse health");
    assert_eq!(health.status, "ok");

    let (status, _, body) = http_get(addr, "/readyz").await;
    assert_eq!(status, 200);
    let ready: ReadyResponse = serde_json::from_str(&body).expect("parse ready");
    assert_eq!(ready.status, "ready");

    let (status, _, body) = http_get(addr, "/version").await;
    assert_eq!(status, 200);
    let version: VersionResponse = serde_json::from_str(&body).expect("parse version");
    assert_eq!(version.name, "raskol-server");
    assert_eq!(version.protocol_version, 1);

    let (status, _, body) = http_get(addr, "/metrics").await;
    assert_eq!(status, 200);
    assert!(body.contains("raskol_http_healthz_total"));

    let (status, _, body) = http_get(addr, "/openapi.json").await;
    assert_eq!(status, 200);
    let doc: serde_json::Value = serde_json::from_str(&body).expect("parse openapi");
    assert_eq!(doc["info"]["title"], "Raskol API");
    assert!(doc["paths"]["/healthz"].is_object());

    handle.abort();
}
