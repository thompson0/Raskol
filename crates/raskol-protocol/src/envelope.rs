use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::PROTOCOL_VERSION;

/// Standard WebSocket wire envelope (`{v, id, type, ts, data}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema, TS)]
pub struct WsEnvelope<T> {
    pub v: u16,
    pub id: Uuid,
    #[serde(rename = "type")]
    pub msg_type: String,
    #[ts(type = "number")]
    pub ts: i64,
    pub data: T,
}

impl<T> WsEnvelope<T> {
    /// Constructs a new protocol v1 WebSocket envelope.
    pub fn new(id: Uuid, msg_type: impl Into<String>, ts: i64, data: T) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            id,
            msg_type: msg_type.into(),
            ts,
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EmptyData;

    #[test]
    fn envelope_serializes_with_type_field() {
        let id = Uuid::nil();
        let env = WsEnvelope::new(id, "ping", 1_763_500_000_000, EmptyData {});
        let json = serde_json::to_value(&env).expect("serialize envelope");

        assert_eq!(json["v"], 1);
        assert_eq!(json["id"], "00000000-0000-0000-0000-000000000000");
        assert_eq!(json["type"], "ping");
        assert_eq!(json["ts"], 1_763_500_000_000_i64);
        assert!(json["data"].is_object());
    }
}
