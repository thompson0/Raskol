//! Authentication primitives: Argon2id password hashing, Ed25519 access tokens, and
//! opaque token generation.
//!
//! The crate is transport-agnostic and reads no configuration itself: TTLs, issuer,
//! audience, and key material are supplied by the caller. Transport adapters decide whether
//! a token arrives in an `Authorization` header or an httpOnly cookie.

pub mod email;
pub mod mfa;
pub mod password;
pub mod service;
pub mod tokens;

pub use mfa::{
    Challenge, EncryptedSecret, MfaCipher, MfaRuntime, generate_recovery_codes,
    generate_totp_secret, hash_recovery_code, normalize_recovery_code,
};
pub use password::PasswordHasher;
pub use service::{
    AuthService, DISPLAY_NAME_MAX_LENGTH, EMAIL_MAX_LENGTH, HANDLE_MAX_LENGTH, HANDLE_MIN_LENGTH,
    IssuedSession, LoginOutcome, PASSWORD_MAX_LENGTH, PASSWORD_MIN_LENGTH, RefreshedTokens,
    RegisterInput, TotpEnrollment,
};
pub use tokens::{
    AccessClaims, AccessTokenIssuer, AuthKeys, IssuedAccessToken, OpaqueToken, ROOM_AUDIENCE,
    RoomClaims, TokenHash, digest_opaque_token,
};

use thiserror::Error;

/// Errors raised by authentication primitives.
#[derive(Debug, Error)]
pub enum AuthError {
    #[error("password hashing failed: {0}")]
    PasswordHash(String),

    #[error("invalid access token")]
    InvalidToken,

    #[error("access token expired")]
    ExpiredToken,

    #[error("invalid credentials")]
    InvalidCredentials,

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("invalid MFA code")]
    MfaInvalid,

    #[error("MFA is not enabled")]
    MfaNotEnabled,

    #[error("MFA is not configured")]
    MfaNotConfigured,

    #[error("MFA challenge expired")]
    ChallengeExpired,

    #[error("conflict: {0}")]
    Conflict(String),

    #[error(transparent)]
    Store(#[from] raskol_store::StoreError),

    #[error("database error: {0}")]
    Db(#[from] raskol_store::DbErr),

    #[error("invalid key material: {0}")]
    InvalidKey(String),

    #[error("cache error: {0}")]
    Cache(#[from] raskol_cache::CacheError),

    #[error("system clock is unavailable")]
    Clock,
}
