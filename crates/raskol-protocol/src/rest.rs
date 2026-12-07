use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

/// Liveness check response (`GET /healthz`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct HealthResponse {
    pub status: String,
}

/// Health status of an individual backing dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum DependencyCheckStatus {
    Ok,
    Unavailable,
    NotConfigured,
}

/// Breakdown of readiness checks (`GET /readyz`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct ReadyChecks {
    pub postgres: DependencyCheckStatus,
    pub redis: DependencyCheckStatus,
}

/// Readiness check response (`GET /readyz`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct ReadyResponse {
    pub status: String,
    pub checks: ReadyChecks,
}

/// Build and protocol version metadata (`GET /version`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct VersionResponse {
    pub name: String,
    pub version: String,
    pub git_sha: String,
    pub protocol_version: u16,
}

/// One ICE server as returned by `GET /v1/ice`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct IceServer {
    pub urls: Vec<String>,
    /// Present for TURN; the ephemeral user is `<expiry>:<user id>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Present for TURN; base64 HMAC-SHA1 of the username with the TURN secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
}

/// ICE configuration for one client (`GET /v1/ice`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct IceResponse {
    pub ice_servers: Vec<IceServer>,
    /// Lifetime of the credentials, in seconds.
    pub ttl_secs: u64,
}
