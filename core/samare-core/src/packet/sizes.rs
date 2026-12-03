// SPDX-License-Identifier: GPL-3.0-or-later

//! Every size of the packet format, in one place.
//!
//! Other modules and the tests derive their offsets from these constants.
//! Changing a size changes the format: `docs/PROTOCOL.md`, the protocol
//! version and the test vectors in `docs/vectors/` follow.

/// Protocol version carried by every packet. Any other value is refused.
pub const PROTOCOL_VERSION: u8 = 1;

/// Size of every packet on the mesh.
pub const PACKET_LEN: usize = 480;

/// Size of the version field.
pub const VERSION_LEN: usize = 1;
/// Size of the TTL field (hops left).
pub const TTL_LEN: usize = 1;
/// Size of the send window number.
pub const WINDOW_LEN: usize = 4;
/// Size of the random packet identifier.
pub const PACKET_ID_LEN: usize = 16;
/// Size of the recipient tag.
pub const TAG_LEN: usize = 8;

/// Size of the clear header.
pub const HEADER_LEN: usize = VERSION_LEN + TTL_LEN + WINDOW_LEN + PACKET_ID_LEN + TAG_LEN;

/// Size of the associated data of the envelope: the header without the TTL.
pub const ASSOCIATED_DATA_LEN: usize = HEADER_LEN - TTL_LEN;

/// Size of the body, after the header.
pub const BODY_LEN: usize = PACKET_LEN - HEADER_LEN;

/// Size of the authentication tag that ends an encrypted body.
pub const AUTH_TAG_LEN: usize = 16;

/// Size of the envelope plaintext.
pub const PLAINTEXT_LEN: usize = BODY_LEN - AUTH_TAG_LEN;

/// Size of the message type field.
pub const TYPE_LEN: usize = 1;
/// Size of the random message identifier, shared by all its fragments.
pub const MESSAGE_ID_LEN: usize = 8;
/// Size of the fragment index field.
pub const FRAGMENT_INDEX_LEN: usize = 1;
/// Size of the field that counts data fragments (k).
pub const DATA_FRAGMENTS_LEN: usize = 1;
/// Size of the field that counts all fragments, parity included (n).
pub const TOTAL_FRAGMENTS_LEN: usize = 1;
/// Size of the message length field.
pub const MESSAGE_LEN_LEN: usize = 3;

/// Size of the plaintext fields before the fragment data.
pub const PLAINTEXT_HEADER_LEN: usize = TYPE_LEN
    + MESSAGE_ID_LEN
    + FRAGMENT_INDEX_LEN
    + DATA_FRAGMENTS_LEN
    + TOTAL_FRAGMENTS_LEN
    + MESSAGE_LEN_LEN;

/// Message bytes carried by one fragment.
pub const FRAGMENT_DATA_LEN: usize = PLAINTEXT_LEN - PLAINTEXT_HEADER_LEN;

/// Most fragments a message may have, parity included, as the format allows.
pub const MAX_FRAGMENTS: usize = u8::MAX as usize;

/// Longest message the format can describe.
pub const MAX_MESSAGE_LEN: usize = MAX_FRAGMENTS * FRAGMENT_DATA_LEN;

/// Most data fragments the app sends or reassembles for one message.
///
/// A rule of the app, not of the format: it can change without a new
/// protocol version. The packet reader does not check it.
pub const MAX_DATA_FRAGMENTS: usize = 64;

/// Length of a send window, in seconds.
pub const WINDOW_SECONDS: u64 = 15 * 60;

// The sizes chosen for version 1.
const _: () = assert!(HEADER_LEN == 30);
const _: () = assert!(BODY_LEN == 450);
const _: () = assert!(PLAINTEXT_LEN == 434);
const _: () = assert!(FRAGMENT_DATA_LEN == 419);
// The message length field must hold the longest message.
const _: () = assert!(MAX_MESSAGE_LEN < 1 << (8 * MESSAGE_LEN_LEN));
const _: () = assert!(MAX_DATA_FRAGMENTS <= MAX_FRAGMENTS);
