//! Forwarding policy: who receives a packet, and when.
//!
//! The rules that decide *whether* a packet goes out are pure and time-injected,
//! so they are tested without a socket or an engine:
//!
//! * a subscriber never receives a delta before a keyframe of that layer;
//! * keyframe requests (PLI) are deduplicated per `(mid, rid)` to one per 500 ms;
//! * a new subscription re-arms the gate, so the newcomer starts on a keyframe.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use uuid::Uuid;

/// Window that collapses a burst of keyframe requests into one.
pub const PLI_INTERVAL: Duration = Duration::from_millis(500);

/// One RTP stream: media id plus optional simulcast layer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrackKey {
    pub mid: String,
    pub rid: Option<String>,
}

impl TrackKey {
    pub fn new(mid: impl Into<String>, rid: Option<&str>) -> Self {
        Self {
            mid: mid.into(),
            rid: rid.map(str::to_owned),
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct TrackState {
    waiting_keyframe: bool,
    last_pli: Option<Instant>,
}

/// Per-track forwarding state and the subscriber list.
#[derive(Debug, Default)]
pub struct Forwarder {
    subscribers: HashMap<TrackKey, Vec<Uuid>>,
    state: HashMap<TrackKey, TrackState>,
}

impl Forwarder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a subscriber. Re-arms the gate so the newcomer's first frame is a keyframe.
    pub fn subscribe(&mut self, user: Uuid, key: &TrackKey) {
        let entry = self.subscribers.entry(key.clone()).or_default();
        if !entry.contains(&user) {
            entry.push(user);
        }
        self.state.entry(key.clone()).or_default().waiting_keyframe = true;
    }

    /// Removes one subscriber from a track.
    pub fn unsubscribe(&mut self, user: Uuid, key: &TrackKey) {
        if let Some(list) = self.subscribers.get_mut(key) {
            list.retain(|subscriber| *subscriber != user);
        }
    }

    /// Removes a subscriber from every track (leave, socket drop, ban).
    pub fn unsubscribe_all(&mut self, user: Uuid) {
        for list in self.subscribers.values_mut() {
            list.retain(|subscriber| *subscriber != user);
        }
    }

    /// Subscribers of a track, in subscription order.
    pub fn subscribers(&self, key: &TrackKey) -> &[Uuid] {
        self.subscribers.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Decides whether a packet may be forwarded, returning who should get it.
    ///
    /// While the gate waits for a keyframe, deltas return an empty list: dropping
    /// them is what prevents a decoder from receiving a delta with no reference.
    pub fn forward(&mut self, key: &TrackKey, is_keyframe: bool) -> Vec<Uuid> {
        let state = self.state.entry(key.clone()).or_default();
        if state.waiting_keyframe {
            if !is_keyframe {
                return Vec::new();
            }
            state.waiting_keyframe = false;
        }

        self.subscribers.get(key).cloned().unwrap_or_default()
    }

    /// Asks for a keyframe if the last request is older than [`PLI_INTERVAL`].
    pub fn request_keyframe(&mut self, key: &TrackKey, now: Instant) -> bool {
        let state = self.state.entry(key.clone()).or_default();
        match state.last_pli {
            Some(previous) if now.saturating_duration_since(previous) < PLI_INTERVAL => false,
            _ => {
                state.last_pli = Some(now);
                true
            }
        }
    }

    /// Re-arms the gate for a layer switch: the next forwarded packet must be a keyframe.
    pub fn wait_keyframe(&mut self, key: &TrackKey) {
        self.state.entry(key.clone()).or_default().waiting_keyframe = true;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::time::{Duration, Instant};

    use uuid::Uuid;

    use super::{Forwarder, PLI_INTERVAL, TrackKey};

    fn key() -> TrackKey {
        TrackKey::new("0", Some("h"))
    }

    #[test]
    fn deltas_are_dropped_until_a_keyframe_arrives() {
        let mut forwarder = Forwarder::new();
        let user = Uuid::now_v7();
        forwarder.subscribe(user, &key());

        assert!(
            forwarder.forward(&key(), false).is_empty(),
            "delta before keyframe"
        );
        assert_eq!(
            forwarder.forward(&key(), true),
            vec![user],
            "keyframe opens the gate"
        );
        assert_eq!(
            forwarder.forward(&key(), false),
            vec![user],
            "delta after keyframe"
        );
    }

    #[test]
    fn a_new_subscriber_rearms_the_gate() {
        let mut forwarder = Forwarder::new();
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();

        forwarder.subscribe(first, &key());
        forwarder.forward(&key(), true);
        assert_eq!(forwarder.forward(&key(), false), vec![first]);

        forwarder.subscribe(second, &key());
        assert!(forwarder.forward(&key(), false).is_empty(), "gate re-armed");
        assert_eq!(forwarder.forward(&key(), true), vec![first, second]);
    }

    #[test]
    fn pli_is_deduplicated_within_half_a_second() {
        let mut forwarder = Forwarder::new();
        let now = Instant::now();
        let key = key();

        assert!(forwarder.request_keyframe(&key, now));
        assert!(!forwarder.request_keyframe(&key, now + Duration::from_millis(100)));
        assert!(!forwarder.request_keyframe(&key, now + PLI_INTERVAL - Duration::from_millis(1)));
        assert!(forwarder.request_keyframe(&key, now + PLI_INTERVAL));
    }

    #[test]
    fn pli_is_per_layer() {
        let mut forwarder = Forwarder::new();
        let now = Instant::now();

        assert!(forwarder.request_keyframe(&TrackKey::new("0", Some("h")), now));
        assert!(forwarder.request_keyframe(&TrackKey::new("0", Some("l")), now));
    }

    #[test]
    fn unsubscribing_stops_the_fanout() {
        let mut forwarder = Forwarder::new();
        let user = Uuid::now_v7();

        forwarder.subscribe(user, &key());
        forwarder.forward(&key(), true);
        forwarder.unsubscribe_all(user);

        assert!(forwarder.subscribers(&key()).is_empty());
        assert!(forwarder.forward(&key(), true).is_empty());
    }

    #[test]
    fn layer_switch_waits_for_the_new_layers_keyframe() {
        let mut forwarder = Forwarder::new();
        let user = Uuid::now_v7();
        let high = TrackKey::new("0", Some("h"));

        forwarder.subscribe(user, &high);
        forwarder.forward(&high, true);

        forwarder.wait_keyframe(&high);
        assert!(forwarder.forward(&high, false).is_empty());
        assert_eq!(forwarder.forward(&high, true), vec![user]);
    }
}
