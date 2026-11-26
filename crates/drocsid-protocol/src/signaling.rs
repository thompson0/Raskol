use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{EmptyData, WsEnvelope, WsErrorData};

/// Media track kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Audio,
    Video,
}

/// Origin source of a published media track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum MediaSource {
    Microphone,
    Camera,
    Screen,
    ScreenAudio,
}

/// Target WebRTC peer connection in the dual-PC signaling model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum IcePeerConnection {
    Pub,
    Sub,
}

/// ICE candidate exchange payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct IceCandidateData {
    pub pc: IcePeerConnection,
    pub candidate: String,
}

/// Initial room signaling snapshot sent on connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RoomSessionReadyData {
    pub participant_id: Uuid,
    pub room_id: Uuid,
}

/// Client-to-server room signaling message variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(tag = "type", content = "data")]
pub enum SignalingClientMessage {
    #[serde(rename = "ice.candidate")]
    IceCandidate(IceCandidateData),
    #[serde(rename = "ping")]
    Ping(EmptyData),
    #[serde(rename = "leave")]
    Leave(EmptyData),
}

/// Server-to-client room signaling message variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(tag = "type", content = "data")]
pub enum SignalingServerMessage {
    #[serde(rename = "session.ready")]
    SessionReady(RoomSessionReadyData),
    #[serde(rename = "ice.candidate")]
    IceCandidate(IceCandidateData),
    #[serde(rename = "error")]
    Error(WsErrorData),
    #[serde(rename = "pong")]
    Pong(EmptyData),
}

/// Root schema container exported to `contracts/ws-signaling.schema.json`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SignalingWsSchema {
    pub envelope: WsEnvelope<serde_json::Value>,
    pub client: SignalingClientMessage,
    pub server: SignalingServerMessage,
}
