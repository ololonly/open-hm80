use crate::constants::{cmd, PACKET_BODY_SIZE, PACKET_SIZE};

/// One protocol packet: `[command][30 bytes][checksum]`.
pub type Packet = [u8; PACKET_SIZE];

/// The keyboard's packet checksum: the sum of the first 31 bytes, modulo 256.
///
/// # Panics
/// If `bytes` holds fewer than 31 bytes.
#[must_use]
pub fn checksum(bytes: &[u8]) -> u8 {
    bytes[..PACKET_BODY_SIZE].iter().fold(0, |sum, &b| sum.wrapping_add(b))
}

/// Build one packet: body, zero padding, checksum.
///
/// # Panics
/// If `body` is longer than 31 bytes. Bodies are built by this crate from fixed-size parts, so that is a bug.
#[must_use]
pub fn pkt(body: &[u8]) -> Packet {
    assert!(body.len() <= PACKET_BODY_SIZE, "packet body is {} bytes, max {PACKET_BODY_SIZE}", body.len());
    let mut packet = [0; PACKET_SIZE];
    packet[..body.len()].copy_from_slice(body);
    packet[PACKET_BODY_SIZE] = checksum(&packet);
    packet
}

/// Copy the first `N` bytes of a slice into an array.
///
/// Used where the length is fixed by a constant, so the conversion cannot fail.
pub(crate) fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&bytes[..N]);
    out
}

fn is_plausible(window: &[u8]) -> bool {
    checksum(window) == window[PACKET_BODY_SIZE] && cmd::is_known(window[0])
}

/// Cuts a byte stream into packets.
///
/// The stream normally stays aligned, because the keyboard sends whole packets. If a checksum fails (the
/// port was opened mid-packet, or bytes were lost), the reader slides forward one byte at a time until it
/// finds a position with a valid checksum and a known command.
///
/// A sum checksum is weak, so a single packet after a realignment must not be trusted. [`crate::Host`]
/// covers that: it only talks to the keyboard after several consistent heartbeats.
#[derive(Debug, Default)]
pub struct PacketReader {
    buf: Vec<u8>,
    desyncs: u64,
    dropped: u64,
}

impl PacketReader {
    /// An empty reader.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add bytes from the port and take out every complete packet.
    pub fn push(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut packets = Vec::new();
        let mut pos = 0;
        let mut searching = false;
        while let Some(window) = self.buf.get(pos..pos + PACKET_SIZE) {
            if is_plausible(window) {
                packets.push(array(window));
                pos += PACKET_SIZE;
                searching = false;
            } else {
                if !searching {
                    self.desyncs += 1;
                }
                searching = true;
                pos += 1;
                self.dropped += 1;
            }
        }
        self.buf.drain(..pos);
        packets
    }

    /// How many times the stream had to be realigned.
    #[must_use]
    pub fn desyncs(&self) -> u64 {
        self.desyncs
    }

    /// Bytes thrown away while realigning.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}
