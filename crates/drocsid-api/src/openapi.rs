use drocsid_protocol::{
    AuthSession, DependencyCheckStatus, ErrorCode, GuestRequest, HealthResponse, LoginRequest,
    LogoutRequest, PasswordResetConfirmRequest, PasswordResetRequest, ProblemDetails, ReadyChecks,
    ReadyResponse, RefreshRequest, RegisterRequest, RegisterResponse, Relationship,
    RelationshipAction, RelationshipKind, RelationshipList, RelationshipUpdateRequest, SelfUser,
    TokenPair, UpdateProfileRequest, UserProfile, VerifyEmailRequest, VersionResponse,
};
use utoipa::OpenApi;

use crate::routes;

/// Compile-time OpenAPI 3.1 specification for the Drocsid HTTP API.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Drocsid API",
        version = "1.0.0",
        description = "Real-time communication platform backend API (v1).",
        license(name = "AGPL-3.0-or-later")
    ),
    paths(
        routes::healthz,
        routes::readyz,
        routes::version,
    ),
    components(
        schemas(
            HealthResponse,
            DependencyCheckStatus,
            ReadyChecks,
            ReadyResponse,
            VersionResponse,
            ErrorCode,
            ProblemDetails,
            RegisterRequest,
            RegisterResponse,
            LoginRequest,
            GuestRequest,
            RefreshRequest,
            LogoutRequest,
            VerifyEmailRequest,
            PasswordResetRequest,
            PasswordResetConfirmRequest,
            TokenPair,
            AuthSession,
            SelfUser,
            UserProfile,
            UpdateProfileRequest,
            RelationshipKind,
            RelationshipAction,
            RelationshipUpdateRequest,
            Relationship,
            RelationshipList,
        )
    ),
    tags(
        (name = "infra", description = "Liveness, readiness, version, and metrics endpoints")
    )
)]
pub struct ApiDoc;
