//! Two `str0m` peers connect over loopback without a browser.
//!
//! This is the smallest harness that proves the engine plumbing the SFU adapter
//! will use: offer/answer, host candidates, and the transmit/receive loop.

#![allow(clippy::expect_used, clippy::panic)]

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Once;
use std::time::{Duration, Instant};

use str0m::media::{Direction, MediaKind};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Input, Output, Rtc, crypto};

static CRYPTO: Once = Once::new();

struct Peer {
    rtc: Rtc,
    socket: UdpSocket,
}

impl Peer {
    fn new(now: Instant) -> Self {
        let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("bind");
        socket.set_nonblocking(true).expect("nonblocking");
        let addr = socket.local_addr().expect("addr");

        let mut rtc = Rtc::new(now);
        rtc.add_local_candidate(Candidate::host(addr, "udp").expect("candidate"));

        Self { rtc, socket }
    }

    /// Sends everything queued and advances timers that are already due.
    fn pump(&mut self) {
        let now = Instant::now();
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(transmit)) => {
                    let _ = self
                        .socket
                        .send_to(&transmit.contents[..], transmit.destination);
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
    }

    /// Feeds every datagram the socket received into the engine.
    fn drain(&mut self) {
        let now = Instant::now();
        let mut buffer = vec![0u8; 2000];
        let destination = self.socket.local_addr().expect("addr");

        while let Ok((len, source)) = self.socket.recv_from(&mut buffer) {
            let Ok(contents) = buffer[..len].try_into() else {
                continue;
            };

            let _ = self.rtc.handle_input(Input::Receive(
                now,
                Receive {
                    proto: Protocol::Udp,
                    source,
                    destination,
                    contents,
                },
            ));
        }
    }
}

#[test]
fn two_peers_reach_connected_over_loopback() {
    CRYPTO.call_once(|| {
        crypto::from_feature_flags().install_process_default();
    });

    let now = Instant::now();
    let mut publisher = Peer::new(now);
    let mut subscriber = Peer::new(now);

    let mut api = publisher.rtc.sdp_api();
    api.add_media(MediaKind::Video, Direction::SendRecv, None, None, None);
    let (offer, pending) = api.apply().expect("offer");

    let answer = subscriber
        .rtc
        .sdp_api()
        .accept_offer(offer)
        .expect("accept offer");
    publisher
        .rtc
        .sdp_api()
        .accept_answer(pending, answer)
        .expect("accept answer");

    let deadline = now + Duration::from_secs(5);
    let mut connected = false;

    while Instant::now() < deadline {
        publisher.pump();
        subscriber.pump();
        publisher.drain();
        subscriber.drain();

        if publisher.rtc.is_connected() && subscriber.rtc.is_connected() {
            connected = true;
            break;
        }

        std::thread::sleep(Duration::from_millis(2));
    }

    assert!(
        connected,
        "publisher={} subscriber={}",
        publisher.rtc.is_connected(),
        subscriber.rtc.is_connected()
    );
}
