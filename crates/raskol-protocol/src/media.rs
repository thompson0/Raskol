//! Room REST payloads (`/v1/rooms`).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use ts_rs::TS;

/// How a room was created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RoomKind {
    Link,
    DmCall,
}

/// Body of `POST /v1/rooms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct CreateRoomRequest {
    pub kind: RoomKind,
}

/// Public view of a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RoomResponse {
    pub id: Uuid,
    pub kind: RoomKind,
    pub participants: u32,
    pub publishers: u32,
    pub closed: bool,
}

/// Result of `POST /v1/rooms/{id}/join`: the token to present on the media socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct JoinRoomResponse {
    pub room_id: Uuid,
    pub room_token: String,
    pub ws_url: String,
    pub expires_in: u64,
}

/// Per-subscriber quality sample sent every 5 s (`qoe` event).
///
/// Integer fields keep the type orderable and free of float comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct QoeSample {
    pub mid: String,
    pub rid: Option<String>,
    /// Round-trip time in milliseconds.
    pub rtt_ms: u32,
    /// Jitter in milliseconds.
    pub jitter_ms: u32,
    /// Packet loss in basis points (0..=10_000).
    pub loss_bps: u32,
    /// Downlink bitrate in kbps for the current layer.
    pub bitrate_kbps: u32,
    /// Whether the subscriber is currently paused.
    pub paused: bool,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::QoeSample;

    #[test]
    fn qoe_sample_round_trips() {
        let sample = QoeSample {
            mid: "0".to_owned(),
            rid: Some("m".to_owned()),
            rtt_ms: 42,
            jitter_ms: 7,
            loss_bps: 15,
            bitrate_kbps: 1_800,
            paused: false,
        };

        let json = serde_json::to_string(&sample).expect("serialise");
        assert!(json.contains(r#""type":"qoe""#) || json.contains(r#""mid":"0""#));
        assert_eq!(
            serde_json::from_str::<QoeSample>(&json).expect("parse"),
            sample
        );
    }
}
