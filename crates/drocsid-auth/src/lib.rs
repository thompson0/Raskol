//! Authentication primitives: Argon2id password hashing, Ed25519 access tokens, and
//! opaque token generation.
//!
//! The crate is transport-agnostic and reads no configuration itself: TTLs, issuer,
//! audience, and key material are supplied by the caller. Transport adapters decide whether
//! a token arrives in an `Authorization` header or an httpOnly cookie.

pub mod password;
pub mod service;
pub mod tokens;

pub use password::PasswordHasher;
pub use service::{
    AuthService, DISPLAY_NAME_MAX_LENGTH, EMAIL_MAX_LENGTH, HANDLE_MAX_LENGTH, HANDLE_MIN_LENGTH,
    IssuedSession, PASSWORD_MAX_LENGTH, PASSWORD_MIN_LENGTH, RefreshedTokens, RegisterInput,
};
pub use tokens::{
    AccessClaims, AccessTokenIssuer, AuthKeys, IssuedAccessToken, OpaqueToken, TokenHash,
    digest_opaque_token,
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

    #[error("conflict: {0}")]
    Conflict(String),

    #[error(transparent)]
    Store(#[from] drocsid_store::StoreError),

    #[error("database error: {0}")]
    Db(#[from] drocsid_store::DbErr),

    #[error("invalid key material: {0}")]
    InvalidKey(String),

    #[error("system clock is unavailable")]
    Clock,
}
