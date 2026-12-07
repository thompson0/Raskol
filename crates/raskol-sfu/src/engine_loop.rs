//! Engine loop: drains each peer's engine, sends transmits and collects media.
//!
//! The loop is deliberately engine-agnostic. A `PeerEngine` returns what it
//! wants to do (transmit a datagram, emit a media packet) and accepts inbound
//! datagrams; the loop routes transmits to a `DatagramSink` and hands media to
//! the room, which applies the forwarding policy.
//!
//! Keeping the shapes here — and tested with fakes — means the `str0m` adapter
//! only has to translate events, not own the routing.

use std::collections::HashMap;
use std::net::SocketAddr;

use uuid::Uuid;

use crate::forwarding::TrackKey;

/// Where transmits go (in production, the worker's `UdpMux`).
pub trait DatagramSink {
    fn send_to(&self, datagram: &[u8], target: SocketAddr) -> bool;
}

impl<T: DatagramSink + ?Sized> DatagramSink for std::sync::Arc<T> {
    fn send_to(&self, datagram: &[u8], target: SocketAddr) -> bool {
        (**self).send_to(datagram, target)
    }
}

/// What one peer engine produced when polled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineOut {
    /// A datagram to put on the wire.
    Transmit {
        target: SocketAddr,
        datagram: Vec<u8>,
    },
    /// A media packet received from the remote peer.
    Media {
        key: TrackKey,
        is_keyframe: bool,
        payload: Vec<u8>,
    },
}

/// One peer connection as the loop sees it.
pub trait PeerEngine {
    /// Returns everything pending, without blocking.
    fn drain(&mut self) -> Vec<EngineOut>;
    /// Feeds one received datagram.
    fn handle(&mut self, datagram: &[u8]);
}

/// Media packet ready to be fanned out by the room.
pub struct InboundMedia {
    pub publisher: Uuid,
    pub key: TrackKey,
    pub is_keyframe: bool,
    pub payload: Vec<u8>,
}

/// Peers of one worker and the sink their transmits go to.
pub struct EngineLoop<S: DatagramSink, E: PeerEngine> {
    peers: HashMap<Uuid, E>,
    sink: S,
}

impl<S: DatagramSink, E: PeerEngine> EngineLoop<S, E> {
    pub fn new(sink: S) -> Self {
        Self {
            peers: HashMap::new(),
            sink,
        }
    }

    /// Registers a peer connection.
    pub fn add_peer(&mut self, user: Uuid, engine: E) {
        self.peers.insert(user, engine);
    }

    /// Removes a peer connection.
    pub fn remove_peer(&mut self, user: Uuid) -> Option<E> {
        self.peers.remove(&user)
    }

    pub fn peers(&self) -> usize {
        self.peers.len()
    }

    /// Routes one received datagram to its peer.
    ///
    /// Returns `false` when the datagram belongs to no known peer, which the
    /// caller should drop.
    pub fn on_datagram(&mut self, user: Uuid, datagram: &[u8]) -> bool {
        match self.peers.get_mut(&user) {
            Some(engine) => {
                engine.handle(datagram);
                true
            }
            None => false,
        }
    }

    /// Drains every peer once: transmits go to the sink, media is returned.
    pub fn pump(&mut self) -> Vec<InboundMedia> {
        let mut media = Vec::new();

        for (publisher, engine) in self.peers.iter_mut() {
            for output in engine.drain() {
                match output {
                    EngineOut::Transmit { target, datagram } => {
                        self.sink.send_to(&datagram, target);
                    }
                    EngineOut::Media {
                        key,
                        is_keyframe,
                        payload,
                    } => media.push(InboundMedia {
                        publisher: *publisher,
                        key,
                        is_keyframe,
                        payload,
                    }),
                }
            }
        }

        media
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::net::{Ipv4Addr, SocketAddr};
    use std::sync::Mutex;

    use uuid::Uuid;

    use super::{DatagramSink, EngineLoop, EngineOut, PeerEngine};
    use crate::forwarding::TrackKey;

    #[derive(Default)]
    struct RecordingSink {
        sent: Mutex<Vec<(SocketAddr, Vec<u8>)>>,
    }

    impl DatagramSink for RecordingSink {
        fn send_to(&self, datagram: &[u8], target: SocketAddr) -> bool {
            self.sent
                .lock()
                .expect("lock")
                .push((target, datagram.to_vec()));
            true
        }
    }

    #[derive(Default)]
    struct FakePeer {
        pending: Vec<EngineOut>,
        received: Vec<Vec<u8>>,
    }

    impl PeerEngine for FakePeer {
        fn drain(&mut self) -> Vec<EngineOut> {
            std::mem::take(&mut self.pending)
        }

        fn handle(&mut self, datagram: &[u8]) {
            self.received.push(datagram.to_vec());
        }
    }

    fn target() -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, 7881))
    }

    #[test]
    fn transmits_reach_the_sink() {
        let sink = std::sync::Arc::new(RecordingSink::default());
        let mut engine_loop = EngineLoop::new(sink.clone());
        let user = Uuid::now_v7();

        engine_loop.add_peer(
            user,
            FakePeer {
                pending: vec![EngineOut::Transmit {
                    target: target(),
                    datagram: b"stun".to_vec(),
                }],
                received: Vec::new(),
            },
        );

        assert!(engine_loop.pump().is_empty());
        let sent = sink.sent.lock().expect("lock");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, target());
        assert_eq!(sent[0].1, b"stun");
    }

    #[test]
    fn media_is_returned_with_its_publisher() {
        let mut engine_loop = EngineLoop::new(std::sync::Arc::new(RecordingSink::default()));
        let user = Uuid::now_v7();

        engine_loop.add_peer(
            user,
            FakePeer {
                pending: vec![EngineOut::Media {
                    key: TrackKey::new("0", Some("h")),
                    is_keyframe: true,
                    payload: vec![1, 2, 3],
                }],
                received: Vec::new(),
            },
        );

        let media = engine_loop.pump();
        assert_eq!(media.len(), 1);
        assert_eq!(media[0].publisher, user);
        assert!(media[0].is_keyframe);
        assert_eq!(media[0].payload, vec![1, 2, 3]);
    }

    #[test]
    fn datagrams_go_to_the_right_peer_and_unknown_ones_are_dropped() {
        let mut engine_loop = EngineLoop::new(std::sync::Arc::new(RecordingSink::default()));
        let user = Uuid::now_v7();
        engine_loop.add_peer(user, FakePeer::default());

        assert!(engine_loop.on_datagram(user, b"rtp"));
        assert!(!engine_loop.on_datagram(Uuid::now_v7(), b"rtp"));
        assert_eq!(engine_loop.peers(), 1);
    }

    #[test]
    fn removing_a_peer_stops_its_outputs() {
        let sink = std::sync::Arc::new(RecordingSink::default());
        let mut engine_loop = EngineLoop::new(sink.clone());
        let user = Uuid::now_v7();

        engine_loop.add_peer(
            user,
            FakePeer {
                pending: vec![EngineOut::Transmit {
                    target: target(),
                    datagram: b"bye".to_vec(),
                }],
                received: Vec::new(),
            },
        );
        engine_loop.remove_peer(user);

        assert!(engine_loop.pump().is_empty());
        assert!(sink.sent.lock().expect("lock").is_empty());
    }
}
