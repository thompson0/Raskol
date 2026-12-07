//! Per-subscriber RTP rewriting.
//!
//! An SFU forwards the same payload to every subscriber, but each leg needs its
//! own SSRC, sequence numbers and often its own payload type. This module does
//! that on the wire format, with no engine dependency, so the bit twiddling is
//! proven before it touches `str0m`.

/// RTP header is at least 12 bytes.
const BASE_HEADER_LEN: usize = 12;

/// Values replaced on the way out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rewrite {
    pub ssrc: u32,
    pub sequence_number: u16,
    pub payload_type: u8,
}

/// Rewrites SSRC, sequence number and payload type of one RTP packet.
///
/// Returns `None` when the packet is too short or is not RTP version 2. The
/// marker bit, CSRC list, header extension and payload are preserved byte for
/// byte; the payload type is limited to 7 bits, as the top bit of that byte is
/// the marker.
pub fn rewrite_rtp(packet: &[u8], rewrite: Rewrite) -> Option<Vec<u8>> {
    if packet.len() < BASE_HEADER_LEN || packet[0] >> 6 != 2 {
        return None;
    }

    let mut out = packet.to_vec();
    out[1] = (out[1] & 0x80) | (rewrite.payload_type & 0x7f);
    out[2..4].copy_from_slice(&rewrite.sequence_number.to_be_bytes());
    out[8..12].copy_from_slice(&rewrite.ssrc.to_be_bytes());
    Some(out)
}

/// First byte is the payload type of a packet, keeping the marker bit.
pub fn payload_type(packet: &[u8]) -> Option<u8> {
    packet.get(1).map(|byte| byte & 0x7f)
}

/// Sequence number of a packet.
pub fn sequence_number(packet: &[u8]) -> Option<u16> {
    let bytes = packet.get(2..4)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// SSRC of a packet.
pub fn ssrc(packet: &[u8]) -> Option<u32> {
    let bytes = packet.get(8..12)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Allocates the outbound SSRC and sequence number of one subscriber leg.
#[derive(Debug, Clone)]
pub struct OutboundRtp {
    ssrc: u32,
    next_sequence: u16,
    payload_type: u8,
}

impl OutboundRtp {
    /// Starts a leg with a random SSRC, a random sequence base and the given PT.
    pub fn new(payload_type: u8, ssrc: u32, first_sequence: u16) -> Self {
        Self {
            ssrc,
            next_sequence: first_sequence,
            payload_type,
        }
    }

    /// Rewrites the packet for this leg and advances the sequence.
    pub fn rewrite(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        let rewritten = rewrite_rtp(
            packet,
            Rewrite {
                ssrc: self.ssrc,
                sequence_number: self.next_sequence,
                payload_type: self.payload_type,
            },
        )?;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        Some(rewritten)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{OutboundRtp, Rewrite, payload_type, rewrite_rtp, sequence_number, ssrc};

    /// Builds a minimal RTP packet: `cc` CSRCs, optional extension, payload.
    fn packet(cc: u8, extension: bool, payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let first = 0x80 | cc; // version 2
        bytes.push(first);
        bytes.push(0xE0); // marker + PT 96
        bytes.extend_from_slice(&7u16.to_be_bytes());
        bytes.extend_from_slice(&1_000u32.to_be_bytes());
        bytes.extend_from_slice(&0xDEAD_BEEFu32.to_be_bytes());

        for csrc in 0..cc {
            bytes.extend_from_slice(&u32::from(csrc).to_be_bytes());
        }

        if extension {
            bytes.extend_from_slice(&0xBEDEu16.to_be_bytes()); // profile
            bytes.extend_from_slice(&1u16.to_be_bytes()); // one word
            bytes.extend_from_slice(&0x1122_3344u32.to_be_bytes());
        }

        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn rewrites_identity_fields_and_keeps_the_payload() {
        let original = packet(0, false, &[9, 8, 7]);
        let rewritten = rewrite_rtp(
            &original,
            Rewrite {
                ssrc: 0x0102_0304,
                sequence_number: 42,
                payload_type: 111,
            },
        )
        .expect("rewrite");

        assert_eq!(ssrc(&rewritten), Some(0x0102_0304));
        assert_eq!(sequence_number(&rewritten), Some(42));
        assert_eq!(payload_type(&rewritten), Some(111));
        assert_eq!(&rewritten[12..], &[9, 8, 7]);
    }

    #[test]
    fn keeps_the_marker_bit() {
        let original = packet(0, false, &[1]);
        let rewritten = rewrite_rtp(
            &original,
            Rewrite {
                ssrc: 1,
                sequence_number: 1,
                payload_type: 96,
            },
        )
        .expect("rewrite");

        assert_eq!(rewritten[1] & 0x80, 0x80, "marker preserved");
    }

    #[test]
    fn keeps_csrcs_and_header_extension() {
        let original = packet(2, true, &[0xAA, 0xBB]);
        let rewritten = rewrite_rtp(
            &original,
            Rewrite {
                ssrc: 7,
                sequence_number: 9,
                payload_type: 100,
            },
        )
        .expect("rewrite");

        assert_eq!(rewritten.len(), original.len());
        assert_eq!(&rewritten[12..20], &original[12..20], "CSRCs untouched");
        assert_eq!(
            &rewritten[20..],
            &original[20..],
            "extension and payload untouched"
        );
    }

    #[test]
    fn rejects_non_rtp_and_short_packets() {
        assert!(
            rewrite_rtp(
                &[],
                Rewrite {
                    ssrc: 1,
                    sequence_number: 1,
                    payload_type: 1
                }
            )
            .is_none()
        );
        let mut wrong_version = packet(0, false, &[1]);
        wrong_version[0] = 0x40; // version 1
        assert!(
            rewrite_rtp(
                &wrong_version,
                Rewrite {
                    ssrc: 1,
                    sequence_number: 1,
                    payload_type: 1
                }
            )
            .is_none()
        );
    }

    #[test]
    fn a_leg_advances_its_sequence_per_packet() {
        let mut leg = OutboundRtp::new(96, 0xABCD_EF01, 65_000);
        let source = packet(0, false, &[1, 2]);

        let first = leg.rewrite(&source).expect("first");
        let second = leg.rewrite(&source).expect("second");

        assert_eq!(sequence_number(&first), Some(65_000));
        assert_eq!(sequence_number(&second), Some(65_001));
        assert_eq!(ssrc(&second), Some(0xABCD_EF01));
        // The source never changes.
        assert_eq!(sequence_number(&source), Some(7));
    }

    #[test]
    fn a_leg_wraps_the_sequence_number() {
        let mut leg = OutboundRtp::new(96, 1, u16::MAX);
        leg.rewrite(&packet(0, false, &[1])).expect("last");
        let wrapped = leg.rewrite(&packet(0, false, &[1])).expect("wrapped");
        assert_eq!(sequence_number(&wrapped), Some(0));
    }
}
