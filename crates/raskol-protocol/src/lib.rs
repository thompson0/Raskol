//! Pure protocol DTOs for Raskol REST and WebSocket contracts.
//!
//! This crate contains no I/O and is the single source of truth for
//! OpenAPI (`utoipa`), JSON Schema (`schemars`), and TypeScript (`ts-rs`)
//! contract generation.

pub mod envelope;
pub mod error;
pub mod gateway;
pub mod identity;
pub mod media;
pub mod rest;
pub mod signaling;

/// Current WebSocket protocol version.
pub const PROTOCOL_VERSION: u16 = 1;

pub use envelope::WsEnvelope;
pub use error::{ErrorCode, ProblemDetails, WsErrorData};
pub use gateway::{
    ChatSendData, EmptyData, GatewayClientMessage, GatewayServerMessage, GatewayWsSchema,
    PresenceSetData, PresenceStatus, PresenceUpdatedData, RelationshipRemovedData,
    RelationshipUpdatedData, SessionReadyData, SubscribeData, UserSummary,
};
pub use identity::{
    AuthSession, GuestRequest, LoginRequest, LoginResponse, LogoutRequest, MfaReauthRequest,
    MfaVerifyRequest, PasswordResetConfirmRequest, PasswordResetRequest, RecoveryCodesResponse,
    RefreshRequest, RegisterRequest, RegisterResponse, Relationship, RelationshipAction,
    RelationshipKind, RelationshipList, RelationshipUpdateRequest, ResendVerificationRequest,
    SelfUser, TokenPair, TotpConfirmRequest, TotpEnrollResponse, UpdateProfileRequest, UserProfile,
    VerifyEmailRequest,
};
pub use media::{CreateRoomRequest, JoinRoomResponse, QoeSample, RoomKind, RoomResponse};
pub use rest::{
    DependencyCheckStatus, HealthResponse, IceResponse, IceServer, ReadyChecks, ReadyResponse,
    VersionResponse,
};
pub use signaling::{
    IceCandidateData, IcePeerConnection, MediaKind, MediaSource, RoomSessionReadyData,
    SignalingClientMessage, SignalingServerMessage, SignalingWsSchema,
};
