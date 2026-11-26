//! Pure protocol DTOs for Drocsid REST and WebSocket contracts.
//!
//! This crate contains no I/O and is the single source of truth for
//! OpenAPI (`utoipa`), JSON Schema (`schemars`), and TypeScript (`ts-rs`)
//! contract generation.

pub mod envelope;
pub mod error;
pub mod gateway;
pub mod rest;
pub mod signaling;

/// Current WebSocket protocol version.
pub const PROTOCOL_VERSION: u16 = 1;

pub use envelope::WsEnvelope;
pub use error::{ErrorCode, ProblemDetails, WsErrorData};
pub use gateway::{
    ChatSendData, EmptyData, GatewayClientMessage, GatewayServerMessage, GatewayWsSchema,
    PresenceStatus, PresenceUpdatedData, SessionReadyData, UserSummary,
};
pub use rest::{
    DependencyCheckStatus, HealthResponse, ReadyChecks, ReadyResponse, VersionResponse,
};
pub use signaling::{
    IceCandidateData, IcePeerConnection, MediaKind, MediaSource, RoomSessionReadyData,
    SignalingClientMessage, SignalingServerMessage, SignalingWsSchema,
};
