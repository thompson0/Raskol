//! Room WebSocket signaling (`/v1/ws`) coordinator (implemented in `002-media-core`).

use thiserror::Error;

/// Errors raised by room signaling handlers.
#[derive(Debug, Error)]
pub enum SignalingError {
    #[error("signaling error: {0}")]
    Internal(String),
}
