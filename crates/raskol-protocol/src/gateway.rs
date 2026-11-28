use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{RelationshipKind, WsEnvelope, WsErrorData};

/// Empty payload for control messages such as `ping` and `pong`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS,
)]
pub struct EmptyData {}

/// User presence status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum PresenceStatus {
    Online,
    Idle,
    Dnd,
    Invisible,
}

/// Compact user representation included in gateway snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct UserSummary {
    pub id: Uuid,
    pub handle: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    pub is_guest: bool,
}

/// Payload for client `presence.set` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct PresenceSetData {
    pub status: PresenceStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
}

/// Visible guilds and conversations the client wants presence for.
///
/// Guild and conversation scopes activate with `007-community` and `008-messaging`; until then the
/// server limits presence to the user and their friends.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS,
)]
pub struct SubscribeData {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guild_ids: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversation_ids: Vec<Uuid>,
}

/// Initial gateway snapshot sent immediately after authenticated connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct SessionReadyData {
    pub session_id: Uuid,
    pub user: UserSummary,
}

/// Payload for client `chat.send` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct ChatSendData {
    pub conversation_id: Uuid,
    pub nonce: Uuid,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment_ids: Option<Vec<Uuid>>,
}

/// Payload for server `presence.updated` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct PresenceUpdatedData {
    pub user_id: Uuid,
    pub status: PresenceStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
}

/// Payload for server `relationship.updated` events, relative to the recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RelationshipUpdatedData {
    pub user: UserSummary,
    pub kind: RelationshipKind,
}

/// Payload for server `relationship.removed` events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct RelationshipRemovedData {
    pub user_id: Uuid,
}

/// Client-to-server gateway message variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(tag = "type", content = "data")]
pub enum GatewayClientMessage {
    #[serde(rename = "chat.send")]
    ChatSend(ChatSendData),
    #[serde(rename = "presence.set")]
    PresenceSet(PresenceSetData),
    #[serde(rename = "subscribe")]
    Subscribe(SubscribeData),
    #[serde(rename = "ping")]
    Ping(EmptyData),
}

/// Server-to-client gateway message variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
#[serde(tag = "type", content = "data")]
pub enum GatewayServerMessage {
    #[serde(rename = "session.ready")]
    SessionReady(SessionReadyData),
    #[serde(rename = "presence.updated")]
    PresenceUpdated(PresenceUpdatedData),
    #[serde(rename = "relationship.updated")]
    RelationshipUpdated(RelationshipUpdatedData),
    #[serde(rename = "relationship.removed")]
    RelationshipRemoved(RelationshipRemovedData),
    #[serde(rename = "error")]
    Error(WsErrorData),
    #[serde(rename = "pong")]
    Pong(EmptyData),
}

/// Root schema container exported to `contracts/ws-gateway.schema.json`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GatewayWsSchema {
    pub envelope: WsEnvelope<serde_json::Value>,
    pub client: GatewayClientMessage,
    pub server: GatewayServerMessage,
}
