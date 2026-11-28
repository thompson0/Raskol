//! Spike S1 — forwarding cost per subscriber.
//!
//! Compares the two forwarding strategies behind ADR-010:
//!
//! * **RTP mode**: the packet payload is shared (`Arc<[u8]>`); fanning out to a
//!   subscriber clones the handle and writes only the header. This is what an
//!   SFU does — it never touches the payload.
//! * **frame mode (proxy)**: every subscriber gets its own copy of the payload,
//!   the cheapest possible lower bound for a mode that must decode and re-encode
//!   per subscriber. Real frame mode costs far more; this only measures the
//!   unavoidable copy.
//!
//! It does not open sockets or speak ICE: the question here is CPU per packet,
//! not conformance. The report in `specs/002-media-core/spikes/S1.md` combines
//! these numbers with the measured encode cost from ffmpeg.
//!
//! ```bash
//! cargo run -q --release -p raskol-spike-media
//! ```

use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

/// Typical RTP payload for the `h` layer (1080p60 at ~5 Mbps).
const PAYLOAD_BYTES: usize = 1200;
/// Packets per second for ~5 Mbps.
const PACKETS_PER_SEC: f64 = 520.0;
/// Subscriber counts to measure.
const SUBSCRIBERS: [usize; 6] = [0, 1, 5, 10, 20, 50];
/// Packets per measurement.
const ITERATIONS: u64 = 200_000;

fn main() {
    let packet: Arc<[u8]> = {
        let mut data = vec![0u8; PAYLOAD_BYTES];
        for (index, byte) in data.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        Arc::from(data)
    };

    println!(
        "payload: {PAYLOAD_BYTES} B  packets/s: {PACKETS_PER_SEC:.0}  iterations: {ITERATIONS}"
    );
    println!();
    println!(
        "{:>4}  {:>12}  {:>12}  {:>10}  {:>10}",
        "subs", "shared ns/pkt", "copied ns/pkt", "ratio", "shared MB/s"
    );

    let mut shared_rows = Vec::new();
    for subscribers in SUBSCRIBERS {
        let shared = time_shared(&packet, subscribers);
        let copied = time_copied(&packet, subscribers);
        let ratio = copied / shared;
        let mbps = throughput_mbps(shared);

        println!(
            "{subscribers:>4}  {:>12.1}  {:>12.1}  {:>9.2}x  {mbps:>10.0}",
            nanos_per_packet(shared),
            nanos_per_packet(copied),
            ratio
        );
        shared_rows.push((subscribers, nanos_per_packet(shared), mbps));
    }

    println!();
    println!("shared fanout cost per extra subscriber:");
    for window in shared_rows.windows(2) {
        let (a_subs, a_ns, _) = window[0];
        let (b_subs, b_ns, _) = window[1];
        let delta = b_ns - a_ns;
        let per_sub = delta / (b_subs - a_subs) as f64;
        println!("  {a_subs:>2} -> {b_subs:>2}: {per_sub:>6.1} ns per packet per subscriber");
    }

    let memcpy_ns = memcpy_baseline();
    println!();
    println!("memcpy baseline ({PAYLOAD_BYTES} B): {memcpy_ns:.1} ns per copy");
}

/// Shared payload: one atomic refcount bump per subscriber.
fn time_shared(packet: &Arc<[u8]>, subscribers: usize) -> f64 {
    let mut sink = vec![0u8; 12];
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        for _ in 0..subscribers {
            let shared = Arc::clone(packet);
            sink[0] = shared[0];
            sink[11] = shared[PAYLOAD_BYTES - 1];
            black_box(&sink);
        }
        black_box(&packet);
    }
    start.elapsed().as_secs_f64()
}

/// Frame-mode proxy: every subscriber copies the whole payload.
fn time_copied(packet: &Arc<[u8]>, subscribers: usize) -> f64 {
    let mut sink = vec![0u8; 12];
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        for _ in 0..subscribers {
            let copy = packet.to_vec();
            sink[0] = copy[0];
            sink[11] = copy[PAYLOAD_BYTES - 1];
            black_box(&sink);
            black_box(&copy);
        }
        black_box(&packet);
    }
    start.elapsed().as_secs_f64()
}

fn memcpy_baseline() -> f64 {
    let source = vec![7u8; PAYLOAD_BYTES];
    let iterations = 1_000_000u64;
    let start = Instant::now();
    for _ in 0..iterations {
        let copy = source.clone();
        black_box(&copy);
    }
    let elapsed = start.elapsed().as_secs_f64();
    elapsed / iterations as f64 * 1e9
}

fn nanos_per_packet(seconds: f64) -> f64 {
    seconds / ITERATIONS as f64 * 1e9
}

/// Payload throughput this core could sustain with the given per-packet cost.
fn throughput_mbps(seconds: f64) -> f64 {
    let per_packet = seconds / ITERATIONS as f64;
    let packets_per_second = 1.0 / per_packet;
    packets_per_second * PAYLOAD_BYTES as f64 * 8.0 / 1e6
}
