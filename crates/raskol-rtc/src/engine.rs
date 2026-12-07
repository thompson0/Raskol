//! Peer session boundary over `str0m`.
//!
//! Everything that knows about `str0m` lives behind this module: the rest of the
//! server speaks SDP strings and byte slices, so a 0.x breaking change stops
//! here (ADR-009).
//!
//! The SFU is always the answerer: browsers offer, we answer.

use std::net::SocketAddr;
use std::time::Instant;

use str0m::change::SdpOffer;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Input, Output, Rtc, RtcError};

/// One peer connection.
pub struct PeerSession {
    rtc: Rtc,
}

impl PeerSession {
    /// Creates an idle session; media is negotiated by an incoming offer.
    pub fn new(now: Instant) -> Self {
        Self { rtc: Rtc::new(now) }
    }

    /// Advertises the worker's UDP socket as a host candidate.
    pub fn add_local_candidate(&mut self, addr: SocketAddr) -> Result<(), RtcError> {
        let candidate = Candidate::host(addr, "udp")?;
        self.rtc.add_local_candidate(candidate);
        Ok(())
    }

    /// Accepts a remote offer and returns our answer, as SDP text.
    pub fn accept_offer(&mut self, sdp: &str) -> Result<String, RtcError> {
        let offer = SdpOffer::from_sdp_string(sdp).map_err(RtcError::Sdp)?;
        let answer = self.rtc.sdp_api().accept_offer(offer)?;
        Ok(answer.to_sdp_string())
    }

    /// Adds a remote candidate sent by the client (trickle ICE).
    pub fn add_remote_candidate(&mut self, candidate: &str) -> Result<(), RtcError> {
        let parsed = Candidate::from_sdp_string(candidate)
            .map_err(|error| RtcError::RemoteSdp(error.to_string()))?;
        self.rtc.add_remote_candidate(parsed);
        Ok(())
    }

    /// Next thing the engine wants to do: transmit a datagram or wait.
    pub fn poll_output(&mut self) -> Result<Output, RtcError> {
        self.rtc.poll_output()
    }

    /// Drains every transmit the engine has queued, advancing due timers.
    ///
    /// The caller owns the socket, so this returns datagrams instead of sending
    /// them: the SFU loop feeds them to `UdpMux::send_to`. Timers that are
    /// already due are applied here — without that, ICE never retransmits.
    pub fn drain_transmits(&mut self, now: Instant) -> Vec<(SocketAddr, Vec<u8>)> {
        let mut datagrams = Vec::new();

        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(transmit)) => {
                    datagrams.push((transmit.destination, transmit.contents.to_vec()));
                }
                Ok(Output::Timeout(due)) => {
                    if due > now {
                        break;
                    }
                    let _ = self.rtc.handle_input(Input::Timeout(due));
                }
                Ok(Output::Event(_)) => {}
                Err(_) => break,
            }
        }

        datagrams
    }

    /// Feeds one received datagram to the engine.
    ///
    /// A datagram the engine cannot parse is dropped, which is the right
    /// behaviour for anything arriving on a public UDP port.
    pub fn handle_receive(
        &mut self,
        now: Instant,
        source: SocketAddr,
        destination: SocketAddr,
        datagram: &[u8],
    ) {
        let Ok(contents) = datagram.try_into() else {
            return;
        };

        let input = Input::Receive(
            now,
            Receive {
                proto: Protocol::Udp,
                source,
                destination,
                contents,
            },
        );
        let _ = self.rtc.handle_input(input);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::time::Instant;

    use str0m::change::SdpOffer;
    use str0m::media::{Direction, MediaKind};
    use str0m::{Rtc, crypto};

    use super::PeerSession;
    use std::sync::Once;

    static CRYPTO: Once = Once::new();

    fn install_crypto() {
        CRYPTO.call_once(|| {
            crypto::from_feature_flags().install_process_default();
        });
    }

    fn video_offer() -> String {
        let now = Instant::now();
        let mut offerer = Rtc::new(now);

        let mut api = offerer.sdp_api();
        api.add_media(MediaKind::Video, Direction::SendRecv, None, None, None);
        let (offer, _pending) = api.apply().expect("offer");

        offer.to_sdp_string()
    }

    #[test]
    fn answers_a_video_offer() {
        install_crypto();

        let sdp = video_offer();
        let mut session = PeerSession::new(Instant::now());

        let answer = session.accept_offer(&sdp).expect("answer");

        assert!(answer.contains("m=video"), "answer keeps the media line");
        assert!(answer.contains("a=ice-ufrag:"), "answer carries ICE");
        assert!(answer.contains("a=fingerprint:"), "answer carries DTLS");
    }

    #[test]
    fn rejects_a_malformed_offer() {
        install_crypto();

        let mut session = PeerSession::new(Instant::now());
        assert!(session.accept_offer("not an sdp").is_err());
    }

    #[test]
    fn accepts_the_worker_socket_as_a_candidate() {
        install_crypto();

        let mut session = PeerSession::new(Instant::now());
        let addr = "127.0.0.1:0".parse().expect("addr");
        session.add_local_candidate(addr).expect("candidate");
    }

    #[test]
    fn drains_ice_transmits_once_a_remote_candidate_exists() {
        install_crypto();

        let now = Instant::now();
        let mut session = PeerSession::new(now);
        session
            .add_local_candidate("127.0.0.1:0".parse().expect("addr"))
            .expect("local candidate");
        session.accept_offer(&video_offer()).expect("answer");

        session
            .add_remote_candidate("candidate:1 1 udp 2130706431 127.0.0.1 5001 typ host")
            .expect("remote candidate");

        let datagrams = session.drain_transmits(Instant::now());
        assert!(
            !datagrams.is_empty(),
            "ICE connectivity checks should be queued"
        );
        assert!(!datagrams[0].1.is_empty(), "datagram carries STUN");
    }

    #[test]
    fn accepts_a_trickled_candidate() {
        install_crypto();

        let mut session = PeerSession::new(Instant::now());
        session
            .add_remote_candidate("candidate:1 1 udp 2130706431 127.0.0.1 5000 typ host")
            .expect("host candidate");
        assert!(session.add_remote_candidate("garbage").is_err());
    }

    #[test]
    fn parses_a_round_tripped_offer() {
        install_crypto();

        let sdp = video_offer();
        assert!(
            SdpOffer::from_sdp_string(&sdp)
                .expect("parse")
                .to_sdp_string()
                .contains("m=video")
        );
    }
}
