//! Account WebSocket gateway coordination.
//!
//! The hub fans presence updates out to every connected gateway socket. Filtering by
//! guild/conversation visibility arrives with the lazy `subscribe` flow.

use raskol_protocol::{PresenceUpdatedData, RelationshipRemovedData, RelationshipUpdatedData};
use tokio::sync::broadcast;
use uuid::Uuid;

/// Seconds before an untouched presence entry expires.
pub const PRESENCE_TTL_SECS: u64 = 60;

/// Redis key for a user's presence entry.
pub fn presence_key(user_id: Uuid) -> String {
    format!("presence:user:{user_id}")
}

/// Event fanned out by the gateway hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayEvent {
    Presence(PresenceUpdatedData),
    RelationshipUpdated {
        recipient: Uuid,
        data: RelationshipUpdatedData,
    },
    RelationshipRemoved {
        recipient: Uuid,
        data: RelationshipRemovedData,
    },
}

/// Fan-out hub for gateway events.
#[derive(Clone)]
pub struct GatewayHub {
    tx: broadcast::Sender<GatewayEvent>,
}

impl GatewayHub {
    /// Creates a hub with the given channel capacity.
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    /// Subscribes a new gateway connection.
    pub fn subscribe(&self) -> broadcast::Receiver<GatewayEvent> {
        self.tx.subscribe()
    }

    /// Publishes an event to all subscribers; connections filter by recipient/visibility.
    pub fn publish(&self, event: GatewayEvent) {
        let _ = self.tx.send(event);
    }
}

impl Default for GatewayHub {
    fn default() -> Self {
        Self::new(256)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raskol_protocol::PresenceStatus;

    #[test]
    fn presence_key_is_namespaced() {
        let id = Uuid::nil();
        assert_eq!(
            presence_key(id),
            "presence:user:00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(PRESENCE_TTL_SECS, 60);
    }

    #[tokio::test]
    async fn hub_fans_presence_out() {
        let hub = GatewayHub::default();
        let mut receiver = hub.subscribe();
        let event = PresenceUpdatedData {
            user_id: Uuid::now_v7(),
            status: PresenceStatus::Dnd,
            activity: Some("Testing".to_owned()),
        };

        hub.publish(GatewayEvent::Presence(event.clone()));
        assert_eq!(
            receiver.recv().await.expect("event"),
            GatewayEvent::Presence(event)
        );
    }
}
