// SPDX-License-Identifier: GPL-3.0-or-later

//! Packet format: fixed-size packets, clear header, envelope plaintext.
//!
//! Every packet is [`PACKET_LEN`] bytes: a clear header of [`HEADER_LEN`]
//! bytes, then an encrypted body that relays cannot read. The format is
//! specified in `docs/PROTOCOL.md` and pinned by `docs/vectors/`.
//!
//! The readers never panic and never allocate from a length read in the
//! input: they are meant to be fuzzed.

mod header;
mod plaintext;
pub mod sizes;
mod window;

pub use header::{Header, Packet, PacketId, RecipientTag};
pub use plaintext::{EnvelopePlaintext, FragmentInfo, MessageId, MessageType, PlaintextError};
pub use sizes::{HEADER_LEN, PACKET_LEN, PROTOCOL_VERSION};
pub use window::{Clock, SystemClock, Window, WindowOffset};

/// Errors raised while writing or reading a packet header.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PacketError {
    /// The operating system random generator failed.
    #[error("the system random generator failed")]
    Random,
    /// The input is not exactly the expected length.
    #[error("wrong length: expected {expected} bytes, got {actual}")]
    Length {
        /// Expected length in bytes.
        expected: usize,
        /// Length of the input.
        actual: usize,
    },
    /// The version byte is not [`PROTOCOL_VERSION`].
    #[error("unsupported protocol version {0}")]
    Version(u8),
}
