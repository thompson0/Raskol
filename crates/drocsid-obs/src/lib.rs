//! Structured JSON logging, OTLP tracing, and Prometheus metrics for Drocsid.

use std::sync::{Mutex, OnceLock};

use http::HeaderName;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{SpanExporter, WithExportConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::SdkTracerProvider;
use thiserror::Error;
use tower_http::request_id::{MakeRequestId, RequestId};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use uuid::Uuid;

/// Header used to propagate trace/request correlation IDs across HTTP boundaries.
pub static TRACE_ID_HEADER: HeaderName = HeaderName::from_static("x-trace-id");

/// Errors raised while initializing telemetry subsystems.
#[derive(Debug, Error)]
pub enum ObsError {
    #[error("failed to initialize metrics recorder: {0}")]
    Metrics(String),

    #[error("failed to initialize OTLP exporter: {0}")]
    Otlp(String),
}

/// Guard holding optional OTLP tracer provider for clean shutdown.
pub struct ObsGuard {
    tracer_provider: Option<SdkTracerProvider>,
}

impl Drop for ObsGuard {
    fn drop(&mut self) {
        if let Some(provider) = self.tracer_provider.take() {
            let _ = provider.shutdown();
        }
    }
}

/// Initializes structured tracing (JSON or compact) and optional OTLP export.
pub fn init_tracing(
    service_name: &str,
    log_level: &str,
    json_logs: bool,
    otlp_endpoint: Option<&str>,
) -> Result<ObsGuard, ObsError> {
    let filter = EnvFilter::try_new(log_level).unwrap_or_else(|_| EnvFilter::new("info"));

    let tracer_provider = match otlp_endpoint {
        Some(endpoint) if !endpoint.trim().is_empty() => {
            let exporter = SpanExporter::builder()
                .with_http()
                .with_endpoint(endpoint)
                .build()
                .map_err(|err| ObsError::Otlp(err.to_string()))?;

            let provider = SdkTracerProvider::builder()
                .with_batch_exporter(exporter)
                .with_resource(
                    Resource::builder()
                        .with_service_name(service_name.to_owned())
                        .build(),
                )
                .build();

            Some(provider)
        }
        _ => None,
    };

    let otel_layer = tracer_provider
        .as_ref()
        .map(|provider| tracing_opentelemetry::layer().with_tracer(provider.tracer("drocsid")));

    let registry = tracing_subscriber::registry().with(filter).with(otel_layer);

    if json_logs {
        let fmt_layer = tracing_subscriber::fmt::layer()
            .json()
            .with_current_span(true)
            .with_span_list(false);
        let _ = registry.with(fmt_layer).try_init();
    } else {
        let fmt_layer = tracing_subscriber::fmt::layer().compact();
        let _ = registry.with(fmt_layer).try_init();
    }

    Ok(ObsGuard { tracer_provider })
}

static PROMETHEUS_HANDLE: OnceLock<PrometheusHandle> = OnceLock::new();
static PROMETHEUS_INIT_LOCK: Mutex<()> = Mutex::new(());

/// Installs (idempotently per process) the global Prometheus metrics recorder
/// and returns its scrape handle.
pub fn init_metrics() -> Result<PrometheusHandle, ObsError> {
    if let Some(existing) = PROMETHEUS_HANDLE.get() {
        return Ok(existing.clone());
    }

    let _guard = PROMETHEUS_INIT_LOCK
        .lock()
        .map_err(|err| ObsError::Metrics(format!("metrics lock poisoned: {err}")))?;

    if let Some(existing) = PROMETHEUS_HANDLE.get() {
        return Ok(existing.clone());
    }

    let handle = PrometheusBuilder::new()
        .install_recorder()
        .map_err(|err| ObsError::Metrics(err.to_string()))?;

    let _ = PROMETHEUS_HANDLE.set(handle.clone());
    Ok(handle)
}

/// Request ID generator producing UUIDv7 trace IDs for `tower-http`.
#[derive(Debug, Clone, Copy, Default)]
pub struct UuidV7MakeRequestId;

impl MakeRequestId for UuidV7MakeRequestId {
    fn make_request_id<B>(&mut self, _request: &http::Request<B>) -> Option<RequestId> {
        let id = Uuid::now_v7().to_string();
        http::HeaderValue::from_str(&id).ok().map(RequestId::new)
    }
}

/// Extracts the `x-trace-id` header or falls back to `"unknown"`.
pub fn extract_trace_id(headers: &http::HeaderMap) -> String {
    headers
        .get(&TRACE_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string())
}
