//! Authentication, password hashing (Argon2id), and Ed25519 token verification.
//!
//! Full implementation arrives in `001-identity`.

use thiserror::Error;

/// Errors raised by authentication primitives.
#[derive(Debug, Error)]
pub enum AuthError {
    #[error("authentication subsystem not yet initialized")]
    NotImplemented,
}
