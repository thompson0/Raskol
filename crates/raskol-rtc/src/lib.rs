//! Adapter isolating `str0m` (0.x) behind a stable Raskol RTC boundary (ADR-009).

pub mod engine;
pub mod rtp;
pub mod transport;

use thiserror::Error;

/// Errors raised by the RTC adapter layer.
#[derive(Debug, Error)]
pub enum RtcError {
    #[error("rtc error: {0}")]
    Internal(String),
}

/// Metadata describing the pinned underlying WebRTC engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RtcEngineInfo {
    pub adapter: &'static str,
    pub str0m_pinned: &'static str,
}

/// Returns compile-time metadata about the pinned `str0m` adapter.
pub fn engine_info() -> RtcEngineInfo {
    let _ = std::any::type_name::<str0m::Rtc>();
    RtcEngineInfo {
        adapter: "raskol-rtc",
        str0m_pinned: "0.26.0",
    }
}
