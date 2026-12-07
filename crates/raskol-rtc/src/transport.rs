//! UDP transport: one port per worker, sessions demultiplexed by ICE ufrag.
//!
//! The SFU binds a single socket (`7881/udp`) and must decide, for every
//! datagram, which session it belongs to. Two lookups cover ICE:
//!
//! 1. **STUN binding requests carry the ufrag**: `USERNAME` is
//!    `<our-ufrag>:<their-ufrag>`, so the first half identifies the session even
//!    before any address is known.
//! 2. **Everything else is routed by source address**, learned from the first
//!    STUN request of that session (and refreshed on ICE restart).
//!
//! This module is deliberately free of `str0m`: it only answers "whose packet is
//! this?" so the engine can stay a pure state machine.

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};

use socket2::{Domain, Protocol, Socket, Type};

/// STUN magic cookie, present in every message.
const STUN_MAGIC_COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
/// STUN Binding Request message type.
const STUN_BINDING_REQUEST: [u8; 2] = [0x00, 0x01];
/// USERNAME attribute type.
const STUN_ATTR_USERNAME: u16 = 0x0006;
/// Fixed STUN header length.
const STUN_HEADER_LEN: usize = 20;

/// A UDP socket bound with `SO_REUSEPORT`, so every worker can own the same port.
pub struct UdpMux {
    socket: UdpSocket,
}

impl UdpMux {
    /// Binds `addr` with `SO_REUSEPORT` and a non-blocking socket.
    pub fn bind(addr: SocketAddr) -> io::Result<Self> {
        let socket = Socket::new(Domain::for_address(addr), Type::DGRAM, Some(Protocol::UDP))?;
        socket.set_reuse_address(true)?;
        #[cfg(unix)]
        socket.set_reuse_port(true)?;
        socket.bind(&addr.into())?;
        socket.set_nonblocking(true)?;

        Ok(Self {
            socket: socket.into(),
        })
    }

    /// Returns the address the socket is bound to (useful with port 0 in tests).
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Receives one datagram.
    pub fn recv_from(&self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        self.socket.recv_from(buffer)
    }

    /// Sends one datagram.
    pub fn send_to(&self, datagram: &[u8], target: SocketAddr) -> io::Result<usize> {
        self.socket.send_to(datagram, target)
    }
}

/// Routes datagrams to sessions by ufrag first, then by source address.
pub struct Demuxer<S> {
    by_ufrag: HashMap<String, S>,
    by_address: HashMap<SocketAddr, S>,
}

impl<S: Clone> Default for Demuxer<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Clone> Demuxer<S> {
    /// Creates an empty demultiplexer.
    pub fn new() -> Self {
        Self {
            by_ufrag: HashMap::new(),
            by_address: HashMap::new(),
        }
    }

    /// Registers a session's local ufrag, as advertised in the SDP.
    pub fn insert(&mut self, session: S, ufrag: impl Into<String>) {
        self.by_ufrag.insert(ufrag.into(), session);
    }

    /// Remembers the source address of a session (learned from its STUN request).
    pub fn learn_address(&mut self, from: SocketAddr, session: S) {
        self.by_address.insert(from, session);
    }

    /// Forgets everything about a session.
    pub fn remove(&mut self, session: &S)
    where
        S: PartialEq,
    {
        self.by_ufrag.retain(|_, value| value != session);
        self.by_address.retain(|_, value| value != session);
    }

    /// Finds the session a datagram belongs to, learning its address on the way.
    pub fn route(&mut self, datagram: &[u8], from: SocketAddr) -> Option<S> {
        if let Some(ufrag) = stun_ufrag(datagram)
            && let Some(session) = self.by_ufrag.get(ufrag).cloned()
        {
            self.by_address.insert(from, session.clone());
            return Some(session);
        }

        self.by_address.get(&from).cloned()
    }

    /// Number of sessions with a known ufrag.
    pub fn len(&self) -> usize {
        self.by_ufrag.len()
    }

    /// Whether no session is registered.
    pub fn is_empty(&self) -> bool {
        self.by_ufrag.is_empty()
    }
}

/// Extracts the local half of the `USERNAME` attribute of a STUN binding request.
///
/// Returns `None` for anything that is not a well-formed binding request, which
/// is the expected case for RTP, RTCP and DTLS.
pub fn stun_ufrag(datagram: &[u8]) -> Option<&str> {
    if datagram.len() < STUN_HEADER_LEN || datagram[0..2] != STUN_BINDING_REQUEST {
        return None;
    }
    if datagram[4..8] != STUN_MAGIC_COOKIE {
        return None;
    }

    let declared = u16::from_be_bytes([datagram[2], datagram[3]]) as usize;
    let end = STUN_HEADER_LEN.checked_add(declared)?.min(datagram.len());

    let mut offset = STUN_HEADER_LEN;
    while offset + 4 <= end {
        let attr_type = u16::from_be_bytes([datagram[offset], datagram[offset + 1]]);
        let attr_len = u16::from_be_bytes([datagram[offset + 2], datagram[offset + 3]]) as usize;
        let value_start = offset + 4;
        let value_end = value_start.checked_add(attr_len)?;
        if value_end > end {
            return None;
        }

        if attr_type == STUN_ATTR_USERNAME {
            let value = std::str::from_utf8(&datagram[value_start..value_end]).ok()?;
            return value.split(':').next();
        }

        // Attributes are padded to a 4-byte boundary.
        offset = value_start + attr_len.div_ceil(4) * 4;
    }

    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::net::{Ipv4Addr, SocketAddr};

    use super::{Demuxer, UdpMux, stun_ufrag};

    fn binding_request(username: &str) -> Vec<u8> {
        let mut message = vec![0x00, 0x01, 0x00, 0x00, 0x21, 0x12, 0xA4, 0x42];
        message.extend_from_slice(&[0u8; 12]);

        let value = username.as_bytes();
        let length = value.len() as u16;
        message.extend_from_slice(&0x0006u16.to_be_bytes());
        message.extend_from_slice(&length.to_be_bytes());
        message.extend_from_slice(value);
        while message.len() % 4 != 0 {
            message.push(0);
        }

        let declared = (message.len() - 20) as u16;
        message[2..4].copy_from_slice(&declared.to_be_bytes());
        message
    }

    #[test]
    fn reads_the_local_half_of_the_username() {
        let message = binding_request("serverUfrag:clientUfrag");
        assert_eq!(stun_ufrag(&message), Some("serverUfrag"));
    }

    #[test]
    fn ignores_non_stun_traffic() {
        let rtp = [0x80, 0x60, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(stun_ufrag(&rtp), None);
    }

    #[test]
    fn rejects_truncated_messages() {
        let mut message = binding_request("a:b");
        message.truncate(22);
        assert_eq!(stun_ufrag(&message), None);
    }

    #[test]
    fn routes_by_ufrag_then_by_learned_address() {
        let mut demux = Demuxer::new();
        demux.insert("session-1", "localUfrag");

        let client = SocketAddr::from((Ipv4Addr::new(203, 0, 113, 9), 5000));
        let message = binding_request("localUfrag:remoteUfrag");
        assert_eq!(demux.route(&message, client), Some("session-1"));

        let rtp = [0x80, 0x60, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(demux.route(&rtp, client), Some("session-1"));
    }

    #[test]
    fn drops_unknown_sources() {
        let mut demux: Demuxer<&str> = Demuxer::new();
        let stranger = SocketAddr::from((Ipv4Addr::new(203, 0, 113, 10), 6000));
        let rtp = [0x80, 0x60, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(demux.route(&rtp, stranger), None);
    }

    #[test]
    fn transmits_and_receives_between_two_sockets() {
        let sender = UdpMux::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("sender");
        let receiver = UdpMux::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("receiver");
        let target = receiver.local_addr().expect("addr");

        assert_eq!(sender.send_to(b"hello", target).expect("send"), 5);

        let mut buffer = [0u8; 64];
        let mut received = Vec::new();
        for _ in 0..50 {
            if let Ok((len, _from)) = receiver.recv_from(&mut buffer) {
                received = buffer[..len].to_vec();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        assert_eq!(received, b"hello".to_vec());
    }

    #[test]
    fn reuse_port_allows_two_workers_on_the_same_port() {
        let first = UdpMux::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("first bind");
        let port = first.local_addr().expect("addr").port();
        let second = UdpMux::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
            .expect("second bind with SO_REUSEPORT");
        assert_eq!(second.local_addr().expect("addr").port(), port);
    }
}
