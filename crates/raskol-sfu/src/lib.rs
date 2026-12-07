//! Selective Forwarding Unit (SFU) worker core (implemented in `002-media-core`).

pub mod engine_loop;
pub mod forwarding;
pub mod manager;
pub mod room;
pub mod room_loop;
pub mod subscription;

use thiserror::Error;

/// Errors raised by SFU room workers.
#[derive(Debug, Error)]
pub enum SfuError {
    #[error("sfu error: {0}")]
    Internal(String),
}

/// Re-exports RTC adapter info for health/diagnostic inspection.
pub fn rtc_info() -> raskol_rtc::RtcEngineInfo {
    raskol_rtc::engine_info()
}
