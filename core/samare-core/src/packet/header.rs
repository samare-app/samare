// SPDX-License-Identifier: GPL-3.0-or-later

//! Clear header and fixed-size packet.
//!
//! Layout of a packet, integers in big-endian:
//!
//! | Field     | Bytes |
//! |-----------|-------|
//! | version   | 1     |
//! | TTL       | 1     |
//! | window    | 4     |
//! | packet id | 16    |
//! | tag       | 8     |
//! | body      | 450   |
//!
//! The TTL is the only field a relay changes. The envelope authenticates
//! the rest of the header as associated data.

use std::fmt;

use super::PacketError;
use super::sizes::{
    ASSOCIATED_DATA_LEN, BODY_LEN, HEADER_LEN, PACKET_ID_LEN, PACKET_LEN, PROTOCOL_VERSION,
    TAG_LEN, TTL_LEN, VERSION_LEN, WINDOW_LEN,
};
use super::window::Window;

const TTL_OFFSET: usize = VERSION_LEN;
const WINDOW_OFFSET: usize = TTL_OFFSET + TTL_LEN;
const PACKET_ID_OFFSET: usize = WINDOW_OFFSET + WINDOW_LEN;
const TAG_OFFSET: usize = PACKET_ID_OFFSET + PACKET_ID_LEN;
const _: () = assert!(TAG_OFFSET + TAG_LEN == HEADER_LEN);

/// Random identifier of a packet: deduplication, and nonce of the envelope.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PacketId([u8; PACKET_ID_LEN]);

impl PacketId {
    /// Draws an identifier from the operating system random generator.
    pub fn random() -> Result<Self, PacketError> {
        let mut bytes = [0u8; PACKET_ID_LEN];
        getrandom::fill(&mut bytes).map_err(|_| PacketError::Random)?;
        Ok(Self(bytes))
    }

    /// Identifier with these bytes, as read from a header.
    pub fn from_bytes(bytes: [u8; PACKET_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Bytes of the identifier.
    pub fn as_bytes(&self) -> &[u8; PACKET_ID_LEN] {
        &self.0
    }
}

impl fmt::Debug for PacketId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PacketId(..)")
    }
}

/// Ephemeral tag that lets the recipient recognize its packets.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecipientTag([u8; TAG_LEN]);

impl RecipientTag {
    /// Tag with these bytes.
    pub fn from_bytes(bytes: [u8; TAG_LEN]) -> Self {
        Self(bytes)
    }

    /// Bytes of the tag.
    pub fn as_bytes(&self) -> &[u8; TAG_LEN] {
        &self.0
    }
}

impl fmt::Debug for RecipientTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecipientTag(..)")
    }
}

/// Clear header of a packet. The version is always [`PROTOCOL_VERSION`].
///
/// `Debug` shows the TTL and the window, never the identifier or the tag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Header {
    ttl: u8,
    window: Window,
    id: PacketId,
    tag: RecipientTag,
}

impl Header {
    /// Header of a new packet.
    pub fn new(ttl: u8, window: Window, id: PacketId, tag: RecipientTag) -> Self {
        Self {
            ttl,
            window,
            id,
            tag,
        }
    }

    /// Hops left.
    pub fn ttl(&self) -> u8 {
        self.ttl
    }

    /// Send window.
    pub fn window(&self) -> Window {
        self.window
    }

    /// Packet identifier.
    pub fn id(&self) -> PacketId {
        self.id
    }

    /// Recipient tag.
    pub fn tag(&self) -> RecipientTag {
        self.tag
    }

    /// Takes one hop off the TTL and returns the new value.
    ///
    /// Returns `None` and leaves the header unchanged when the TTL is
    /// already 0.
    pub fn decrement_ttl(&mut self) -> Option<u8> {
        self.ttl = self.ttl.checked_sub(1)?;
        Some(self.ttl)
    }

    /// Encodes the header.
    pub fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut bytes = [0u8; HEADER_LEN];
        bytes[0] = PROTOCOL_VERSION;
        bytes[TTL_OFFSET] = self.ttl;
        bytes[WINDOW_OFFSET..PACKET_ID_OFFSET].copy_from_slice(&self.window.to_bytes());
        bytes[PACKET_ID_OFFSET..TAG_OFFSET].copy_from_slice(self.id.as_bytes());
        bytes[TAG_OFFSET..].copy_from_slice(self.tag.as_bytes());
        bytes
    }

    /// Reads a header of exactly [`HEADER_LEN`] bytes.
    ///
    /// Refuses any other length and any version but [`PROTOCOL_VERSION`].
    /// Every TTL, window, identifier and tag is accepted.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PacketError> {
        let bytes: &[u8; HEADER_LEN] = bytes.try_into().map_err(|_| PacketError::Length {
            expected: HEADER_LEN,
            actual: bytes.len(),
        })?;
        if bytes[0] != PROTOCOL_VERSION {
            return Err(PacketError::Version(bytes[0]));
        }
        Ok(Self {
            ttl: bytes[TTL_OFFSET],
            window: Window::from_bytes(field(bytes, WINDOW_OFFSET)),
            id: PacketId::from_bytes(field(bytes, PACKET_ID_OFFSET)),
            tag: RecipientTag::from_bytes(field(bytes, TAG_OFFSET)),
        })
    }

    /// Associated data of the envelope: the header without the TTL.
    pub fn associated_data(&self) -> [u8; ASSOCIATED_DATA_LEN] {
        let header = self.to_bytes();
        let mut data = [0u8; ASSOCIATED_DATA_LEN];
        data[..TTL_OFFSET].copy_from_slice(&header[..TTL_OFFSET]);
        data[TTL_OFFSET..].copy_from_slice(&header[TTL_OFFSET + TTL_LEN..]);
        data
    }
}

impl fmt::Debug for Header {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Header")
            .field("ttl", &self.ttl)
            .field("window", &self.window)
            .finish_non_exhaustive()
    }
}

/// A packet as it travels on the mesh: header, then opaque body.
#[derive(Clone, PartialEq, Eq)]
pub struct Packet {
    header: Header,
    body: [u8; BODY_LEN],
}

impl Packet {
    /// Packet with this header and body.
    pub fn new(header: Header, body: [u8; BODY_LEN]) -> Self {
        Self { header, body }
    }

    /// Clear header.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Clear header, for a relay that takes one hop off the TTL.
    pub fn header_mut(&mut self) -> &mut Header {
        &mut self.header
    }

    /// Body: an encrypted envelope, opaque to relays.
    pub fn body(&self) -> &[u8; BODY_LEN] {
        &self.body
    }

    /// Encodes the packet.
    pub fn to_bytes(&self) -> [u8; PACKET_LEN] {
        let mut bytes = [0u8; PACKET_LEN];
        bytes[..HEADER_LEN].copy_from_slice(&self.header.to_bytes());
        bytes[HEADER_LEN..].copy_from_slice(&self.body);
        bytes
    }

    /// Reads a packet of exactly [`PACKET_LEN`] bytes.
    ///
    /// Refuses any other length and any version but [`PROTOCOL_VERSION`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PacketError> {
        let bytes: &[u8; PACKET_LEN] = bytes.try_into().map_err(|_| PacketError::Length {
            expected: PACKET_LEN,
            actual: bytes.len(),
        })?;
        let header = Header::from_bytes(&bytes[..HEADER_LEN])?;
        let mut body = [0u8; BODY_LEN];
        body.copy_from_slice(&bytes[HEADER_LEN..]);
        Ok(Self { header, body })
    }
}

impl fmt::Debug for Packet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Packet")
            .field("header", &self.header)
            .finish_non_exhaustive()
    }
}

/// Copies the fixed-size field that starts at `offset`.
fn field<const N: usize>(bytes: &[u8; HEADER_LEN], offset: usize) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(&bytes[offset..offset + N]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> Header {
        Header::new(
            7,
            Window::from_number(0x0102_0304),
            PacketId::from_bytes([0xaa; PACKET_ID_LEN]),
            RecipientTag::from_bytes([0xbb; TAG_LEN]),
        )
    }

    #[test]
    fn header_layout() {
        let bytes = header().to_bytes();
        assert_eq!(bytes[0], PROTOCOL_VERSION);
        assert_eq!(bytes[1], 7);
        assert_eq!(bytes[2..6], [1, 2, 3, 4]);
        assert_eq!(bytes[6..22], [0xaa; 16]);
        assert_eq!(bytes[22..30], [0xbb; 8]);
    }

    #[test]
    fn header_round_trip() {
        let header = header();
        assert_eq!(Header::from_bytes(&header.to_bytes()).unwrap(), header);
    }

    #[test]
    fn header_refuses_other_lengths() {
        let bytes = header().to_bytes();
        for len in [0, HEADER_LEN - 1] {
            assert!(matches!(
                Header::from_bytes(&bytes[..len]),
                Err(PacketError::Length { expected: HEADER_LEN, actual }) if actual == len
            ));
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert!(matches!(
            Header::from_bytes(&longer),
            Err(PacketError::Length { .. })
        ));
    }

    #[test]
    fn header_refuses_other_versions() {
        for version in [0, 2, 0xff] {
            let mut bytes = header().to_bytes();
            bytes[0] = version;
            assert!(matches!(
                Header::from_bytes(&bytes),
                Err(PacketError::Version(v)) if v == version
            ));
        }
    }

    #[test]
    fn associated_data_skips_the_ttl() {
        let mut header = header();
        let data = header.associated_data();
        let bytes = header.to_bytes();
        assert_eq!(data[0], bytes[0]);
        assert_eq!(data[1..], bytes[2..]);
        header.decrement_ttl();
        assert_eq!(header.associated_data(), data);
    }

    #[test]
    fn ttl_decrement_stops_at_zero() {
        let mut header = Header::new(
            1,
            Window::from_number(0),
            PacketId::from_bytes([0; PACKET_ID_LEN]),
            RecipientTag::from_bytes([0; TAG_LEN]),
        );
        assert_eq!(header.decrement_ttl(), Some(0));
        assert_eq!(header.decrement_ttl(), None);
        assert_eq!(header.ttl(), 0);
    }

    #[test]
    fn random_ids_differ() {
        assert_ne!(PacketId::random().unwrap(), PacketId::random().unwrap());
    }

    #[test]
    fn packet_round_trip() {
        let mut body = [0u8; BODY_LEN];
        body[0] = 1;
        body[BODY_LEN - 1] = 2;
        let packet = Packet::new(header(), body);
        let bytes = packet.to_bytes();
        assert_eq!(bytes[..HEADER_LEN], header().to_bytes());
        assert_eq!(bytes[HEADER_LEN..], body);
        assert_eq!(Packet::from_bytes(&bytes).unwrap(), packet);
    }

    #[test]
    fn packet_refuses_other_lengths() {
        let bytes = Packet::new(header(), [0; BODY_LEN]).to_bytes();
        for len in [0, HEADER_LEN, PACKET_LEN - 1] {
            assert!(matches!(
                Packet::from_bytes(&bytes[..len]),
                Err(PacketError::Length { expected: PACKET_LEN, actual }) if actual == len
            ));
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert!(Packet::from_bytes(&longer).is_err());
    }

    #[test]
    fn packet_refuses_other_versions() {
        let mut bytes = Packet::new(header(), [0; BODY_LEN]).to_bytes();
        bytes[0] = 2;
        assert!(matches!(
            Packet::from_bytes(&bytes),
            Err(PacketError::Version(2))
        ));
    }

    #[test]
    fn relay_changes_only_the_ttl() {
        let mut packet = Packet::new(header(), [0x55; BODY_LEN]);
        let before = packet.to_bytes();
        packet.header_mut().decrement_ttl();
        let after = packet.to_bytes();
        assert_eq!(after[1], before[1] - 1);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[2..], before[2..]);
    }

    #[test]
    fn debug_hides_identifier_and_tag() {
        let header = header();
        let shown = format!("{:?}", Packet::new(header, [0x55; BODY_LEN]));
        assert!(shown.contains("ttl: 7"));
        assert!(!shown.contains("170"), "{shown}"); // 0xaa
        assert!(!shown.contains("187"), "{shown}"); // 0xbb
        assert!(!shown.contains("85"), "{shown}"); // 0x55
        assert_eq!(format!("{:?}", header.id()), "PacketId(..)");
        assert_eq!(format!("{:?}", header.tag()), "RecipientTag(..)");
    }
}
