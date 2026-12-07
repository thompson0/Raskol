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
