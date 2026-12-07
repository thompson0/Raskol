//! Room fan-out: from one publisher's packet to the subscribers' writers.
//!
//! The room sits between the engine and the forwarding policy: the engine says
//! "here is a packet for `(mid, rid)`", the [`Forwarder`] decides whether it may
//! leave and who gets it, and each subscriber's writer receives it.
//!
//! No packet is copied per subscriber here — writers receive a shared slice —
//! and the publisher never receives its own media back.

use std::collections::HashMap;

use uuid::Uuid;

use crate::forwarding::{Forwarder, TrackKey};

/// Where a subscriber's media goes (in production, the peer's `StreamTx`).
pub trait PeerSink {
    /// Writes one packet; returns whether the engine accepted it.
    fn write_media(&mut self, key: &TrackKey, payload: &[u8]) -> bool;
}

/// Subscribers of a room and the forwarding policy between them.
pub struct MediaRoom<S: PeerSink> {
    subscribers: HashMap<Uuid, S>,
    forwarder: Forwarder,
}

impl<S: PeerSink> Default for MediaRoom<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: PeerSink> MediaRoom<S> {
    pub fn new() -> Self {
        Self {
            subscribers: HashMap::new(),
            forwarder: Forwarder::new(),
        }
    }

    /// Registers a subscriber's writer.
    pub fn add_subscriber(&mut self, user: Uuid, sink: S) {
        self.subscribers.insert(user, sink);
        self.publish_participants();
    }

    /// Removes a subscriber and every subscription it had.
    pub fn remove_subscriber(&mut self, user: Uuid) {
        self.subscribers.remove(&user);
        self.forwarder.unsubscribe_all(user);
        self.publish_participants();
    }

    fn publish_participants(&self) {
        metrics::gauge!("raskol_room_participants").set(self.subscribers.len() as f64);
    }

    /// Subscribes a registered user to a track (layer).
    pub fn subscribe(&mut self, user: Uuid, key: &TrackKey) {
        self.forwarder.subscribe(user, key);
    }

    /// Delivers one packet from `publisher` to everyone subscribed to the track.
    ///
    /// Returns how many writers accepted it. Deltas are dropped while the track
    /// waits for a keyframe, and the publisher is never a recipient.
    pub fn on_media(
        &mut self,
        publisher: Uuid,
        key: &TrackKey,
        is_keyframe: bool,
        payload: &[u8],
    ) -> usize {
        let recipients = self.forwarder.forward(key, is_keyframe);

        let mut delivered = 0;
        for user in recipients {
            if user == publisher {
                continue;
            }
            if let Some(sink) = self.subscribers.get_mut(&user)
                && sink.write_media(key, payload)
            {
                delivered += 1;
            }
        }
        if delivered > 0 {
            metrics::counter!("raskol_rtp_forwarded_bytes")
                .increment((payload.len() * delivered) as u64);
        }
        delivered
    }

    /// Number of registered subscribers.
    pub fn subscribers(&self) -> usize {
        self.subscribers.len()
    }

    /// Asks the publisher for a keyframe if the dedupe window allows it.
    pub fn request_keyframe(&mut self, key: &TrackKey, now: std::time::Instant) -> bool {
        let requested = self.forwarder.request_keyframe(key, now);
        if requested {
            metrics::counter!("raskol_pli_total").increment(1);
        }
        requested
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::time::Instant;

    use uuid::Uuid;

    use super::{MediaRoom, PeerSink};
    use crate::forwarding::TrackKey;

    #[derive(Default)]
    struct Recorder {
        writes: Vec<(TrackKey, usize)>,
        accept: bool,
    }

    impl Recorder {
        fn accepting() -> Self {
            Self {
                writes: Vec::new(),
                accept: true,
            }
        }
    }

    impl PeerSink for Recorder {
        fn write_media(&mut self, key: &TrackKey, payload: &[u8]) -> bool {
            self.writes.push((key.clone(), payload.len()));
            self.accept
        }
    }

    fn key() -> TrackKey {
        TrackKey::new("0", Some("h"))
    }

    #[test]
    fn deltas_reach_nobody_until_a_keyframe() {
        let mut room = MediaRoom::new();
        let publisher = Uuid::now_v7();
        let viewer = Uuid::now_v7();
        room.add_subscriber(viewer, Recorder::accepting());
        room.subscribe(viewer, &key());

        assert_eq!(room.on_media(publisher, &key(), false, &[0u8; 16]), 0);
        assert_eq!(room.on_media(publisher, &key(), true, &[0u8; 16]), 1);
        assert_eq!(room.on_media(publisher, &key(), false, &[0u8; 16]), 1);
    }

    #[test]
    fn the_publisher_never_receives_its_own_media() {
        let mut room = MediaRoom::new();
        let publisher = Uuid::now_v7();
        room.add_subscriber(publisher, Recorder::accepting());
        room.subscribe(publisher, &key());

        assert_eq!(room.on_media(publisher, &key(), true, &[0u8; 8]), 0);
    }

    #[test]
    fn one_keyframe_reaches_every_subscriber() {
        let mut room = MediaRoom::new();
        let publisher = Uuid::now_v7();
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();

        room.add_subscriber(first, Recorder::accepting());
        room.add_subscriber(second, Recorder::accepting());
        room.subscribe(first, &key());
        room.subscribe(second, &key());

        assert_eq!(room.on_media(publisher, &key(), true, &[0u8; 1200]), 2);
        assert_eq!(room.subscribers(), 2);
    }

    #[test]
    fn removing_a_subscriber_stops_delivery() {
        let mut room = MediaRoom::new();
        let publisher = Uuid::now_v7();
        let viewer = Uuid::now_v7();

        room.add_subscriber(viewer, Recorder::accepting());
        room.subscribe(viewer, &key());
        room.on_media(publisher, &key(), true, &[0u8; 8]);

        room.remove_subscriber(viewer);
        assert_eq!(room.on_media(publisher, &key(), false, &[0u8; 8]), 0);
    }

    #[test]
    fn a_sink_that_refuses_the_write_is_not_counted() {
        let mut room = MediaRoom::new();
        let publisher = Uuid::now_v7();
        let viewer = Uuid::now_v7();

        room.add_subscriber(
            viewer,
            Recorder {
                writes: Vec::new(),
                accept: false,
            },
        );
        room.subscribe(viewer, &key());

        assert_eq!(room.on_media(publisher, &key(), true, &[0u8; 8]), 0);
    }

    #[test]
    fn keyframe_requests_respect_the_dedupe_window() {
        let mut room: MediaRoom<Recorder> = MediaRoom::new();
        let now = Instant::now();
        let key = key();

        assert!(room.request_keyframe(&key, now));
        assert!(!room.request_keyframe(&key, now));
    }
}
