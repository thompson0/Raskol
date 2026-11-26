//! Account WebSocket gateway (`/v1/gateway`) coordinator (implemented in `001-identity` / `008-messaging`).

use thiserror::Error;

/// Errors raised by gateway handlers.
#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("gateway error: {0}")]
    Internal(String),
}
