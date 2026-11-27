//! Authentication primitives: Argon2id password hashing, Ed25519 access tokens, and
//! opaque token generation.
//!
//! The crate is transport-agnostic and reads no configuration itself: TTLs, issuer,
//! audience, and key material are supplied by the caller. Transport adapters decide whether
//! a token arrives in an `Authorization` header or an httpOnly cookie.

pub mod password;
pub mod tokens;

pub use password::PasswordHasher;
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

    #[error("invalid key material: {0}")]
    InvalidKey(String),

    #[error("system clock is unavailable")]
    Clock,
}
