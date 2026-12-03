// SPDX-License-Identifier: GPL-3.0-or-later

//! Plaintext of the envelope between contacts: one fragment of a message.
//!
//! Layout, integers in big-endian:
//!
//! | Field              | Bytes |
//! |--------------------|-------|
//! | type               | 1     |
//! | message id         | 8     |
//! | fragment index     | 1     |
//! | data fragments (k) | 1     |
//! | all fragments (n)  | 1     |
//! | message length     | 3     |
//! | data               | 419   |
//!
//! A message is cut into k data fragments of 419 bytes, the last one padded
//! with zeros. Fragments k to n - 1 carry parity. The reader refuses any
//! plaintext that breaks one of the rules of [`EnvelopePlaintext::new`].

use std::fmt;

use super::PacketError;
use super::sizes::{
    DATA_FRAGMENTS_LEN, FRAGMENT_DATA_LEN, FRAGMENT_INDEX_LEN, MESSAGE_ID_LEN, MESSAGE_LEN_LEN,
    PLAINTEXT_HEADER_LEN, PLAINTEXT_LEN, TOTAL_FRAGMENTS_LEN, TYPE_LEN,
};

const MESSAGE_ID_OFFSET: usize = TYPE_LEN;
const FRAGMENT_INDEX_OFFSET: usize = MESSAGE_ID_OFFSET + MESSAGE_ID_LEN;
const DATA_FRAGMENTS_OFFSET: usize = FRAGMENT_INDEX_OFFSET + FRAGMENT_INDEX_LEN;
const TOTAL_FRAGMENTS_OFFSET: usize = DATA_FRAGMENTS_OFFSET + DATA_FRAGMENTS_LEN;
const MESSAGE_LEN_OFFSET: usize = TOTAL_FRAGMENTS_OFFSET + TOTAL_FRAGMENTS_LEN;
const _: () = assert!(MESSAGE_LEN_OFFSET + MESSAGE_LEN_LEN == PLAINTEXT_HEADER_LEN);
const _: () = assert!(MESSAGE_LEN_LEN <= 4);

/// Errors raised while writing or reading an envelope plaintext.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlaintextError {
    /// The plaintext is not exactly [`PLAINTEXT_LEN`] bytes long.
    #[error("wrong plaintext length: expected {PLAINTEXT_LEN} bytes, got {0}")]
    Length(usize),
    /// The type is unknown, reserved, or not carried by an envelope.
    #[error("message type {0} is not allowed in an envelope")]
    Type(u8),
    /// k is 0, n is below k, or a message of one fragment has parity.
    #[error("invalid fragment counts")]
    FragmentCounts,
    /// The fragment index is not below n.
    #[error("fragment index out of range")]
    FragmentIndex,
    /// The message length does not need exactly k fragments.
    #[error("message length out of range")]
    MessageLength,
    /// The last data fragment has a non-zero byte after the message end.
    #[error("non-zero byte after the end of the message")]
    Padding,
}

/// Type of the content, from one registry for all plaintexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageType {
    /// Ordinary Olm message.
    OlmMessage,
    /// Initial Olm message (pre-key message), which opens a session.
    OlmPreKey,
    /// Megolm group message. Reserved: refused until groups exist.
    Megolm,
    /// Contact request. Only valid in its own encrypted body, never in an
    /// envelope between contacts.
    ContactRequest,
}

impl MessageType {
    /// Value of the type field. 0 is never a type.
    pub const fn to_byte(self) -> u8 {
        match self {
            Self::OlmMessage => 0x01,
            Self::OlmPreKey => 0x02,
            Self::Megolm => 0x03,
            Self::ContactRequest => 0x04,
        }
    }

    /// Type with this value, or `None` if the value is unknown.
    pub const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            0x01 => Some(Self::OlmMessage),
            0x02 => Some(Self::OlmPreKey),
            0x03 => Some(Self::Megolm),
            0x04 => Some(Self::ContactRequest),
            _ => None,
        }
    }

    /// Whether an envelope between contacts may carry this type.
    pub const fn allowed_in_envelope(self) -> bool {
        matches!(self, Self::OlmMessage | Self::OlmPreKey)
    }
}

/// Random identifier of a message, shared by all its fragments.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MessageId([u8; MESSAGE_ID_LEN]);

impl MessageId {
    /// Draws an identifier from the operating system random generator.
    pub fn random() -> Result<Self, PacketError> {
        let mut bytes = [0u8; MESSAGE_ID_LEN];
        getrandom::fill(&mut bytes).map_err(|_| PacketError::Random)?;
        Ok(Self(bytes))
    }

    /// Identifier with these bytes, as read from a plaintext.
    pub fn from_bytes(bytes: [u8; MESSAGE_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Bytes of the identifier.
    pub fn as_bytes(&self) -> &[u8; MESSAGE_ID_LEN] {
        &self.0
    }
}

impl fmt::Debug for MessageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MessageId(..)")
    }
}

/// Place of a fragment in its message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FragmentInfo {
    /// Index of this fragment, from 0 to n - 1. From k on, a parity fragment.
    pub index: u8,
    /// k: data fragments, from 1 to 255.
    pub data_fragments: u8,
    /// n: all fragments, parity included, from k to 255. 1 when k is 1.
    pub total_fragments: u8,
    /// Length of the whole message in bytes, from `(k - 1) * 419 + 1` to
    /// `k * 419`, or from 0 to 419 when k is 1.
    pub message_len: u32,
}

impl FragmentInfo {
    /// Whether this fragment carries parity rather than message bytes.
    pub fn is_parity(&self) -> bool {
        self.index >= self.data_fragments
    }

    /// Message bytes in this fragment, or `None` for a parity fragment.
    ///
    /// Only meaningful once the counts and length are checked.
    fn data_len(&self) -> Option<usize> {
        if self.is_parity() {
            return None;
        }
        let start = usize::from(self.index) * FRAGMENT_DATA_LEN;
        let len = usize::try_from(self.message_len).ok()?;
        Some(len.saturating_sub(start).min(FRAGMENT_DATA_LEN))
    }
}

/// Plaintext of an envelope between contacts.
///
/// `Debug` shows the type and the place of the fragment, never the message
/// identifier or the data.
#[derive(Clone, PartialEq, Eq)]
pub struct EnvelopePlaintext {
    message_type: MessageType,
    message_id: MessageId,
    fragment: FragmentInfo,
    data: [u8; FRAGMENT_DATA_LEN],
}

impl EnvelopePlaintext {
    /// Builds a plaintext, with the same checks as [`Self::from_bytes`]:
    /// - the type is an Olm message, ordinary or initial;
    /// - 1 ≤ k ≤ n, and n = 1 when k = 1;
    /// - the index is below n;
    /// - the message needs exactly k fragments of 419 bytes;
    /// - in the last data fragment, every byte after the message end is 0.
    pub fn new(
        message_type: MessageType,
        message_id: MessageId,
        fragment: FragmentInfo,
        data: [u8; FRAGMENT_DATA_LEN],
    ) -> Result<Self, PlaintextError> {
        check(message_type.to_byte(), &fragment, &data)?;
        Ok(Self {
            message_type,
            message_id,
            fragment,
            data,
        })
    }

    /// Type of the content.
    pub fn message_type(&self) -> MessageType {
        self.message_type
    }

    /// Identifier of the message.
    pub fn message_id(&self) -> MessageId {
        self.message_id
    }

    /// Place of this fragment in its message.
    pub fn fragment(&self) -> FragmentInfo {
        self.fragment
    }

    /// All 419 data bytes, padding included.
    pub fn data(&self) -> &[u8; FRAGMENT_DATA_LEN] {
        &self.data
    }

    /// Message bytes in a data fragment, without the padding. All 419 bytes
    /// in a parity fragment.
    pub fn payload(&self) -> &[u8] {
        match self.fragment.data_len() {
            Some(len) => &self.data[..len],
            None => &self.data,
        }
    }

    /// Encodes the plaintext.
    pub fn to_bytes(&self) -> [u8; PLAINTEXT_LEN] {
        let mut bytes = [0u8; PLAINTEXT_LEN];
        bytes[0] = self.message_type.to_byte();
        bytes[MESSAGE_ID_OFFSET..FRAGMENT_INDEX_OFFSET].copy_from_slice(self.message_id.as_bytes());
        bytes[FRAGMENT_INDEX_OFFSET] = self.fragment.index;
        bytes[DATA_FRAGMENTS_OFFSET] = self.fragment.data_fragments;
        bytes[TOTAL_FRAGMENTS_OFFSET] = self.fragment.total_fragments;
        let length = self.fragment.message_len.to_be_bytes();
        bytes[MESSAGE_LEN_OFFSET..PLAINTEXT_HEADER_LEN]
            .copy_from_slice(&length[length.len() - MESSAGE_LEN_LEN..]);
        bytes[PLAINTEXT_HEADER_LEN..].copy_from_slice(&self.data);
        bytes
    }

    /// Reads a plaintext of exactly [`PLAINTEXT_LEN`] bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PlaintextError> {
        let bytes: &[u8; PLAINTEXT_LEN] = bytes
            .try_into()
            .map_err(|_| PlaintextError::Length(bytes.len()))?;
        let mut length = [0u8; 4];
        length[4 - MESSAGE_LEN_LEN..]
            .copy_from_slice(&bytes[MESSAGE_LEN_OFFSET..PLAINTEXT_HEADER_LEN]);
        let fragment = FragmentInfo {
            index: bytes[FRAGMENT_INDEX_OFFSET],
            data_fragments: bytes[DATA_FRAGMENTS_OFFSET],
            total_fragments: bytes[TOTAL_FRAGMENTS_OFFSET],
            message_len: u32::from_be_bytes(length),
        };
        let mut data = [0u8; FRAGMENT_DATA_LEN];
        data.copy_from_slice(&bytes[PLAINTEXT_HEADER_LEN..]);
        check(bytes[0], &fragment, &data)?;
        let message_type =
            MessageType::from_byte(bytes[0]).ok_or(PlaintextError::Type(bytes[0]))?;
        let mut message_id = [0u8; MESSAGE_ID_LEN];
        message_id.copy_from_slice(&bytes[MESSAGE_ID_OFFSET..FRAGMENT_INDEX_OFFSET]);
        Ok(Self {
            message_type,
            message_id: MessageId::from_bytes(message_id),
            fragment,
            data,
        })
    }
}

impl fmt::Debug for EnvelopePlaintext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnvelopePlaintext")
            .field("message_type", &self.message_type)
            .field("fragment", &self.fragment)
            .finish_non_exhaustive()
    }
}

/// The rules shared by writing and reading, in the order of the fields.
fn check(
    type_byte: u8,
    fragment: &FragmentInfo,
    data: &[u8; FRAGMENT_DATA_LEN],
) -> Result<(), PlaintextError> {
    if !MessageType::from_byte(type_byte).is_some_and(MessageType::allowed_in_envelope) {
        return Err(PlaintextError::Type(type_byte));
    }
    let k = usize::from(fragment.data_fragments);
    let n = usize::from(fragment.total_fragments);
    if k == 0 || n < k || (k == 1 && n != 1) {
        return Err(PlaintextError::FragmentCounts);
    }
    if usize::from(fragment.index) >= n {
        return Err(PlaintextError::FragmentIndex);
    }
    let len = usize::try_from(fragment.message_len).map_err(|_| PlaintextError::MessageLength)?;
    let floor = (k - 1) * FRAGMENT_DATA_LEN;
    if len > k * FRAGMENT_DATA_LEN || (k > 1 && len <= floor) {
        return Err(PlaintextError::MessageLength);
    }
    if usize::from(fragment.index) == k - 1 && data[len - floor..].iter().any(|&byte| byte != 0) {
        return Err(PlaintextError::Padding);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::sizes::MAX_MESSAGE_LEN;

    const ID: [u8; MESSAGE_ID_LEN] = [0x11; MESSAGE_ID_LEN];

    fn info(index: u8, k: u8, n: u8, len: usize) -> FragmentInfo {
        FragmentInfo {
            index,
            data_fragments: k,
            total_fragments: n,
            message_len: u32::try_from(len).unwrap(),
        }
    }

    fn padded(payload: &[u8]) -> [u8; FRAGMENT_DATA_LEN] {
        let mut data = [0u8; FRAGMENT_DATA_LEN];
        data[..payload.len()].copy_from_slice(payload);
        data
    }

    fn build(fragment: FragmentInfo, data: [u8; FRAGMENT_DATA_LEN]) -> Result<(), PlaintextError> {
        EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            fragment,
            data,
        )
        .map(|_| ())
    }

    #[test]
    fn type_registry() {
        for byte in 0..=u8::MAX {
            match MessageType::from_byte(byte) {
                Some(message_type) => assert_eq!(message_type.to_byte(), byte),
                None => assert!(byte == 0 || byte > 4),
            }
        }
        assert!(MessageType::OlmMessage.allowed_in_envelope());
        assert!(MessageType::OlmPreKey.allowed_in_envelope());
        assert!(!MessageType::Megolm.allowed_in_envelope());
        assert!(!MessageType::ContactRequest.allowed_in_envelope());
    }

    #[test]
    fn layout() {
        let plaintext = EnvelopePlaintext::new(
            MessageType::OlmPreKey,
            MessageId::from_bytes([1, 2, 3, 4, 5, 6, 7, 8]),
            info(3, 3, 4, 2 * FRAGMENT_DATA_LEN + 0x0102),
            [0x77; FRAGMENT_DATA_LEN],
        )
        .unwrap();
        let bytes = plaintext.to_bytes();
        assert_eq!(bytes[0], 2);
        assert_eq!(bytes[1..9], [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(bytes[9..12], [3, 3, 4]);
        // 2 * 419 + 0x0102 = 1096 = 0x000448
        assert_eq!(bytes[12..15], [0x00, 0x04, 0x48]);
        assert_eq!(bytes[15..], [0x77; FRAGMENT_DATA_LEN]);
        assert!(plaintext.fragment().is_parity());
    }

    #[test]
    fn round_trip_and_payload() {
        let plaintext = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(0, 1, 1, 5),
            padded(b"hello"),
        )
        .unwrap();
        let read = EnvelopePlaintext::from_bytes(&plaintext.to_bytes()).unwrap();
        assert_eq!(read, plaintext);
        assert_eq!(read.payload(), b"hello");
        assert!(!read.fragment().is_parity());
    }

    #[test]
    fn payload_of_each_fragment() {
        let len = FRAGMENT_DATA_LEN + 10;
        let first = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(0, 2, 3, len),
            [0x01; FRAGMENT_DATA_LEN],
        )
        .unwrap();
        assert_eq!(first.payload().len(), FRAGMENT_DATA_LEN);
        let last = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(1, 2, 3, len),
            padded(&[0x02; 10]),
        )
        .unwrap();
        assert_eq!(last.payload(), [0x02; 10]);
        let parity = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(2, 2, 3, len),
            [0x03; FRAGMENT_DATA_LEN],
        )
        .unwrap();
        assert_eq!(parity.payload(), [0x03; FRAGMENT_DATA_LEN]);
    }

    #[test]
    fn empty_message() {
        assert_eq!(build(info(0, 1, 1, 0), [0; FRAGMENT_DATA_LEN]), Ok(()));
        assert_eq!(
            build(info(0, 1, 1, 0), padded(&[1])),
            Err(PlaintextError::Padding)
        );
    }

    #[test]
    fn refuses_types_outside_the_envelope() {
        let mut bytes = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(0, 1, 1, 0),
            [0; FRAGMENT_DATA_LEN],
        )
        .unwrap()
        .to_bytes();
        for byte in [0, 3, 4, 5, 0xff] {
            bytes[0] = byte;
            assert_eq!(
                EnvelopePlaintext::from_bytes(&bytes),
                Err(PlaintextError::Type(byte))
            );
        }
        for message_type in [MessageType::Megolm, MessageType::ContactRequest] {
            assert_eq!(
                EnvelopePlaintext::new(
                    message_type,
                    MessageId::from_bytes(ID),
                    info(0, 1, 1, 0),
                    [0; FRAGMENT_DATA_LEN]
                ),
                Err(PlaintextError::Type(message_type.to_byte()))
            );
        }
    }

    #[test]
    fn fragment_counts() {
        let zeros = [0; FRAGMENT_DATA_LEN];
        assert_eq!(
            build(info(0, 0, 0, 0), zeros),
            Err(PlaintextError::FragmentCounts)
        );
        assert_eq!(
            build(info(0, 0, 1, 0), zeros),
            Err(PlaintextError::FragmentCounts)
        );
        assert_eq!(
            build(info(0, 3, 2, 900), zeros),
            Err(PlaintextError::FragmentCounts)
        );
        // A single fragment never has parity.
        assert_eq!(
            build(info(0, 1, 2, 0), zeros),
            Err(PlaintextError::FragmentCounts)
        );
        let full = [1; FRAGMENT_DATA_LEN];
        assert_eq!(build(info(0, 2, 2, 838), full), Ok(()));
        assert_eq!(build(info(0, 255, 255, MAX_MESSAGE_LEN), full), Ok(()));
    }

    #[test]
    fn fragment_index() {
        let full = [1; FRAGMENT_DATA_LEN];
        assert_eq!(build(info(3, 2, 4, 838), full), Ok(()));
        assert_eq!(
            build(info(4, 2, 4, 838), full),
            Err(PlaintextError::FragmentIndex)
        );
        assert_eq!(
            build(info(1, 1, 1, 0), full),
            Err(PlaintextError::FragmentIndex)
        );
        assert_eq!(
            build(info(255, 255, 255, MAX_MESSAGE_LEN), full),
            Err(PlaintextError::FragmentIndex)
        );
    }

    #[test]
    fn message_length_needs_exactly_k_fragments() {
        let full = [1; FRAGMENT_DATA_LEN];
        let zeros = [0; FRAGMENT_DATA_LEN];
        assert_eq!(build(info(0, 1, 1, FRAGMENT_DATA_LEN), full), Ok(()));
        assert_eq!(
            build(info(0, 1, 1, FRAGMENT_DATA_LEN + 1), full),
            Err(PlaintextError::MessageLength)
        );
        // k = 2: from 420 to 838 bytes.
        assert_eq!(
            build(info(0, 2, 2, 419), full),
            Err(PlaintextError::MessageLength)
        );
        assert_eq!(build(info(1, 2, 2, 420), padded(&[1])), Ok(()));
        assert_eq!(build(info(1, 2, 2, 838), full), Ok(()));
        assert_eq!(
            build(info(0, 2, 2, 839), full),
            Err(PlaintextError::MessageLength)
        );
        // The length is checked in parity fragments too.
        assert_eq!(
            build(info(2, 2, 3, 419), full),
            Err(PlaintextError::MessageLength)
        );
        // The 3-byte field holds more than the format allows.
        assert_eq!(
            build(info(0, 255, 255, MAX_MESSAGE_LEN + 1), zeros),
            Err(PlaintextError::MessageLength)
        );
    }

    #[test]
    fn padding_is_checked_in_the_last_data_fragment_only() {
        let full = [1; FRAGMENT_DATA_LEN];
        // Last data fragment: 10 message bytes, then zeros.
        let mut data = padded(&[1; 10]);
        assert_eq!(build(info(1, 2, 3, 429), data), Ok(()));
        data[FRAGMENT_DATA_LEN - 1] = 1;
        assert_eq!(
            build(info(1, 2, 3, 429), data),
            Err(PlaintextError::Padding)
        );
        data[FRAGMENT_DATA_LEN - 1] = 0;
        data[10] = 1;
        assert_eq!(
            build(info(1, 2, 3, 429), data),
            Err(PlaintextError::Padding)
        );
        // First data fragment and parity fragment: any byte.
        assert_eq!(build(info(0, 2, 3, 429), full), Ok(()));
        assert_eq!(build(info(2, 2, 3, 429), full), Ok(()));
    }

    #[test]
    fn reader_refuses_what_the_writer_refuses() {
        let mut bytes = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(0, 1, 1, 3),
            padded(b"abc"),
        )
        .unwrap()
        .to_bytes();
        bytes[PLAINTEXT_LEN - 1] = 1;
        assert_eq!(
            EnvelopePlaintext::from_bytes(&bytes),
            Err(PlaintextError::Padding)
        );
        bytes[PLAINTEXT_LEN - 1] = 0;
        bytes[TOTAL_FRAGMENTS_OFFSET] = 2;
        assert_eq!(
            EnvelopePlaintext::from_bytes(&bytes),
            Err(PlaintextError::FragmentCounts)
        );
        bytes[TOTAL_FRAGMENTS_OFFSET] = 1;
        bytes[MESSAGE_LEN_OFFSET] = 1;
        assert_eq!(
            EnvelopePlaintext::from_bytes(&bytes),
            Err(PlaintextError::MessageLength)
        );
    }

    #[test]
    fn reader_refuses_other_lengths() {
        for len in [0, PLAINTEXT_LEN - 1, PLAINTEXT_LEN + 1] {
            assert_eq!(
                EnvelopePlaintext::from_bytes(&vec![0; len]),
                Err(PlaintextError::Length(len))
            );
        }
    }

    #[test]
    fn debug_hides_identifier_and_data() {
        let plaintext = EnvelopePlaintext::new(
            MessageType::OlmMessage,
            MessageId::from_bytes(ID),
            info(0, 1, 1, 5),
            padded(b"hello"),
        )
        .unwrap();
        let shown = format!("{plaintext:?}");
        assert!(shown.contains("OlmMessage"), "{shown}");
        assert!(!shown.contains("104"), "{shown}"); // b'h'
        assert!(!shown.contains("17"), "{shown}"); // 0x11
        assert_eq!(format!("{:?}", plaintext.message_id()), "MessageId(..)");
    }
}
