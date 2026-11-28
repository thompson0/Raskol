//! Identity DTOs for the REST auth, profile, and relationship endpoints.
//!
//! Structs that carry passwords or tokens intentionally do not derive `Debug` and are never
//! serialized into logs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

/// Account registration payload.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RegisterRequest {
    pub email: String,
    pub handle: String,
    pub password: String,
    pub display_name: String,
}

/// Response returned after registration; the account still needs e-mail verification to unlock
/// guild and DM creation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RegisterResponse {
    pub user: SelfUser,
}

/// Password login payload.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// Guest session payload for room-only access.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct GuestRequest {
    pub device_id: String,
}

/// Refresh-token rotation payload.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

/// Logout payload; revokes the refresh-token family.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct LogoutRequest {
    pub refresh_token: String,
}

/// E-mail verification payload.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct VerifyEmailRequest {
    pub token: String,
}

/// Asks for another verification link. The response is always generic.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct ResendVerificationRequest {
    pub email: String,
}

/// Password reset request payload. The response is always generic.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct PasswordResetRequest {
    pub email: String,
}

/// Password reset confirmation payload.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct PasswordResetConfirmRequest {
    pub token: String,
    pub password: String,
}

/// Rotating access/refresh token pair.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
}

/// Authenticated session returned by login and guest entry.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct AuthSession {
    pub access_token: String,
    pub refresh_token: String,
    pub user: SelfUser,
}

/// Login outcome: a full session or a short-lived MFA challenge.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LoginResponse {
    Ok {
        session: AuthSession,
    },
    MfaRequired {
        challenge_token: String,
        expires_in: u64,
    },
}

/// Response for starting TOTP enrollment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct TotpEnrollResponse {
    pub secret: String,
    pub otpauth_url: String,
}

/// Confirms a pending TOTP factor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct TotpConfirmRequest {
    pub code: String,
}

/// Recovery codes returned exactly once after confirmation/regeneration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RecoveryCodesResponse {
    pub recovery_codes: Vec<String>,
}

/// Verifies an MFA challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct MfaVerifyRequest {
    pub challenge_token: String,
    pub code: String,
}

/// Re-authentication for disabling MFA or regenerating recovery codes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct MfaReauthRequest {
    pub password: String,
    pub code: String,
}

/// Private account view (`GET /v1/users/@me`); includes e-mail fields only for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct SelfUser {
    pub id: Uuid,
    pub handle: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<String>,
    pub is_guest: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    pub email_verified: bool,
    pub mfa_enabled: bool,
}

/// Public profile view (`GET /v1/users/{id}`); never exposes e-mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct UserProfile {
    pub id: Uuid,
    pub handle: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<String>,
    pub is_guest: bool,
}

/// Partial profile update; absent fields stay unchanged.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS,
)]
pub struct UpdateProfileRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<String>,
}

/// Relationship state as stored for the current user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipKind {
    Friend,
    RequestIn,
    RequestOut,
    Blocked,
}

/// Relationship action accepted by `PUT /v1/relationships/{user_id}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipAction {
    Friend,
    Blocked,
}

/// Body of the relationship upsert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RelationshipUpdateRequest {
    pub kind: RelationshipAction,
}

/// One relationship entry with the compact peer summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct Relationship {
    pub user: UserSummary,
    pub kind: RelationshipKind,
}

/// Grouped relationship lists returned by `GET /v1/relationships`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS,
)]
pub struct RelationshipList {
    pub friends: Vec<UserSummary>,
    pub incoming: Vec<UserSummary>,
    pub outgoing: Vec<UserSummary>,
    pub blocked: Vec<UserSummary>,
}

use crate::UserSummary;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationship_kinds_use_snake_case() {
        let value = serde_json::to_value(RelationshipKind::RequestOut).expect("serialize kind");
        assert_eq!(value, "request_out");
    }

    #[test]
    fn profile_update_omits_untouched_fields() {
        let value = serde_json::to_value(UpdateProfileRequest::default()).expect("serialize patch");
        assert_eq!(value, serde_json::json!({}));
    }

    #[test]
    fn session_serializes_tokens_and_user() {
        let session = AuthSession {
            access_token: "access".to_owned(),
            refresh_token: "refresh".to_owned(),
            user: SelfUser {
                id: Uuid::nil(),
                handle: "alice".to_owned(),
                display_name: "Alice".to_owned(),
                bio: None,
                avatar_url: None,
                banner_url: None,
                is_guest: false,
                email: Some("alice@example.com".to_owned()),
                email_verified: true,
                mfa_enabled: false,
            },
        };

        let value = serde_json::to_value(&session).expect("serialize session");
        assert_eq!(value["access_token"], "access");
        assert_eq!(value["user"]["email_verified"], true);
        assert!(value["user"].get("bio").is_none());
    }
}
