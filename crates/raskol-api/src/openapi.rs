use raskol_protocol::{
    AuthSession, DependencyCheckStatus, ErrorCode, GuestRequest, HealthResponse, LoginRequest,
    LoginResponse, LogoutRequest, MfaReauthRequest, MfaVerifyRequest, PasswordResetConfirmRequest,
    PasswordResetRequest, ProblemDetails, ReadyChecks, ReadyResponse, RecoveryCodesResponse,
    RefreshRequest, RegisterRequest, RegisterResponse, Relationship, RelationshipAction,
    RelationshipKind, RelationshipList, RelationshipUpdateRequest, SelfUser, TokenPair,
    TotpConfirmRequest, TotpEnrollResponse, UpdateProfileRequest, UserProfile, VerifyEmailRequest,
    VersionResponse,
};
use utoipa::OpenApi;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};

use crate::routes;

/// Compile-time OpenAPI 3.1 specification for the Raskol HTTP API.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Raskol API",
        version = "1.0.0",
        description = "Real-time communication platform backend API (v1).",
        license(name = "AGPL-3.0-or-later")
    ),
    paths(
        routes::healthz,
        routes::readyz,
        routes::version,
        crate::auth::register,
        crate::auth::login,
        crate::auth::guest,
        crate::auth::refresh,
        crate::auth::logout,
        crate::auth::verify_email,
        crate::auth::request_verification,
        crate::auth::request_password_reset,
        crate::auth::confirm_password_reset,
        crate::auth::me,
        crate::ice::ice_servers,
        crate::rooms::create,
        crate::rooms::get_room,
        crate::rooms::join,
        crate::rooms::close,
        crate::mfa::enroll,
        crate::mfa::confirm,
        crate::mfa::verify,
        crate::mfa::disable,
        crate::mfa::recovery_codes,
        crate::users::patch_me,
        crate::users::get_user,
        crate::relationships::list,
        crate::relationships::upsert,
        crate::relationships::delete,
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
            LoginResponse,
            TotpEnrollResponse,
            TotpConfirmRequest,
            RecoveryCodesResponse,
            MfaVerifyRequest,
            MfaReauthRequest,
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
    modifiers(&SecurityAddon),
    tags(
        (name = "infra", description = "Liveness, readiness, version, and metrics endpoints"),
        (name = "auth", description = "Registration, login, guests, tokens, and private profile"),
        (name = "users", description = "Public profiles and the current account"),
        (name = "relationships", description = "Friends, requests, and blocks")
    )
)]
pub struct ApiDoc;

struct SecurityAddon;

impl utoipa::Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.security_schemes.insert(
            "bearer_auth".to_owned(),
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            )
            .into(),
        );
    }
}
