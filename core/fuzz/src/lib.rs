// SPDX-License-Identifier: GPL-3.0-or-later

//! Properties checked by the fuzz targets, one function per target.
//!
//! The targets in `fuzz_targets/` only call these functions. The functions
//! panic when a property fails: libFuzzer reports the panic as a crash, and
//! `cargo test` replays seeds and regressions through the same code.
//!
//! Every target checks at least:
//! - the reader never panics;
//! - strict reading: when `read(b)` succeeds, `write(read(b)) == b`;
//! - an oracle from `docs/PROTOCOL.md` when the rule can be checked outside
//!   the reader. The oracles copy the rules of the specification. They never
//!   call the reader's own checks.
//!
//! Time is bounded by the `-timeout` of libFuzzer. Memory is bounded by
//! [`LimitedAllocator`]: any single allocation over [`ALLOCATION_LIMIT`]
//! aborts, in a fuzz run as in `cargo test`. The targets read neither the
//! clock nor the random generator: an input always gives the same result.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;

use samare_core::contact_card::ContactCard;
use samare_core::packet::{EnvelopePlaintext, Header, Packet, PlaintextError};

pub mod seeds;

/// Largest single allocation a target may make: 1 MiB.
///
/// An allocation sized from a length read in the input shows up here. Every
/// input is at most a few hundred bytes.
pub const ALLOCATION_LIMIT: usize = 1 << 20;

/// The system allocator, which aborts on any allocation over
/// [`ALLOCATION_LIMIT`].
///
/// The `-malloc_limit_mb` option of libFuzzer needs a sanitizer to see
/// allocations, and the targets run without one on the stable toolchain.
/// libFuzzer reports the abort as a crash and saves the input.
pub struct LimitedAllocator;

impl LimitedAllocator {
    fn check(size: usize) {
        if size > ALLOCATION_LIMIT {
            // No allocation here: the allocator must not call itself.
            let _ = std::io::stderr().write_all(b"allocation over the 1 MiB limit\n");
            std::process::abort();
        }
    }
}

// The only unsafe code of the fuzz crate: GlobalAlloc is an unsafe trait.
// Every call goes to the system allocator unchanged, after the size check.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for LimitedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::check(layout.size());
        // SAFETY: same contract as the caller's, forwarded as is.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::check(layout.size());
        // SAFETY: same contract as the caller's, forwarded as is.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: same contract as the caller's, forwarded as is.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        Self::check(new_size);
        // SAFETY: same contract as the caller's, forwarded as is.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: LimitedAllocator = LimitedAllocator;

/// A fuzz target: its name, its property, and the longest input worth trying.
pub struct Target {
    /// Name of the target, as in `fuzz_targets/` and `regressions/`.
    pub name: &'static str,
    /// The property. Panics when it fails.
    pub check: fn(&[u8]),
    /// `-max_len` of libFuzzer for this target.
    pub max_len: usize,
}

/// Every fuzz target.
pub const TARGETS: &[Target] = &[
    Target {
        name: "contact_card_bytes",
        check: contact_card_bytes,
        max_len: 256,
    },
    Target {
        name: "contact_card_link",
        check: contact_card_link,
        max_len: 512,
    },
    Target {
        name: "packet_header",
        check: packet_header,
        max_len: 512,
    },
    Target {
        name: "plaintext",
        check: plaintext,
        max_len: 512,
    },
];

/// `ContactCard::from_bytes`.
pub fn contact_card_bytes(data: &[u8]) {
    let Ok(card) = ContactCard::from_bytes(data) else {
        return;
    };
    assert_eq!(card.to_bytes(), data, "card bytes do not round-trip");

    // Oracle, docs/ARCHITECTURE.md §4: version 1, two keys of 32 bytes, then
    // a nickname of 1 to 64 bytes and its length.
    assert_eq!(data[0], 1, "card version");
    let nickname_len = usize::from(data[65]);
    assert!((1..=64).contains(&nickname_len), "nickname length");
    assert_eq!(data.len(), 66 + nickname_len, "card length");
    // A key has a single encoding: the highest bit of X25519 is never set.
    assert_eq!(data[64] & 0x80, 0, "canonical agreement key");

    let link = card.to_link();
    let again = ContactCard::from_link(&link).expect("the link of a valid card is read back");
    assert!(again == card, "card link does not round-trip");
}

/// `ContactCard::from_link`. The input is tried as is, and after the link
/// prefix when it does not start with it.
pub fn contact_card_link(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    contact_card_link_text(text);
    if !text.starts_with(samare_core::contact_card::CARD_PREFIX) {
        contact_card_link_text(&format!("{}{text}", samare_core::contact_card::CARD_PREFIX));
    }
}

fn contact_card_link_text(text: &str) {
    let Ok(card) = ContactCard::from_link(text) else {
        return;
    };
    // Canonical base64url without padding and the exact prefix: one card has
    // a single link.
    assert_eq!(card.to_link(), text, "card link does not round-trip");
    let fragment = &text[samare_core::contact_card::CARD_PREFIX.len()..];
    assert!(
        fragment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "card link has a character outside base64url"
    );
}

/// `Header::from_bytes`, `Header::decrement_ttl` and `Packet::from_bytes`.
pub fn packet_header(data: &[u8]) {
    header(data);
    if let Some(prefix) = data.get(..30) {
        header(prefix);
    }

    let packet = Packet::from_bytes(data);
    // Oracle, docs/PROTOCOL.md §2: 480 bytes and version 1, every other
    // field accepted.
    assert_eq!(
        packet.is_ok(),
        data.len() == 480 && data[0] == 1,
        "packet accepted or refused against the specification"
    );
    if let Ok(packet) = packet {
        assert_eq!(packet.to_bytes(), data, "packet does not round-trip");
        assert_eq!(packet.header().to_bytes(), data[..30], "packet header");
        assert_eq!(packet.body(), &data[30..], "packet body");
    }
}

fn header(data: &[u8]) {
    let header = Header::from_bytes(data);
    // Oracle, docs/PROTOCOL.md §2: 30 bytes and version 1, every other field
    // accepted.
    assert_eq!(
        header.is_ok(),
        data.len() == 30 && data[0] == 1,
        "header accepted or refused against the specification"
    );
    let Ok(mut header) = header else {
        return;
    };
    assert_eq!(header.to_bytes(), data, "header does not round-trip");
    assert_eq!(header.ttl(), data[1], "TTL");
    assert_eq!(
        header.window().number(),
        u32::from_be_bytes([data[2], data[3], data[4], data[5]]),
        "window, big-endian"
    );

    // Associated data, docs/PROTOCOL.md §2.5: the header without the TTL.
    let mut associated = data.to_vec();
    associated.remove(1);
    assert_eq!(header.associated_data(), associated[..], "associated data");

    // TTL, docs/PROTOCOL.md §2.1: minus one, never below 0, nothing else
    // changes.
    let before = header;
    match header.decrement_ttl() {
        Some(ttl) => {
            assert_eq!(u16::from(ttl) + 1, u16::from(data[1]), "decremented TTL");
            assert_eq!(header.ttl(), ttl, "TTL kept after decrement");
        }
        None => {
            assert_eq!(data[1], 0, "only a TTL of 0 cannot be decremented");
            assert!(header == before, "a TTL of 0 leaves the header unchanged");
        }
    }
    let mut expected = data.to_vec();
    expected[1] = header.ttl();
    assert_eq!(
        header.to_bytes(),
        expected[..],
        "decrement changes the TTL only"
    );
}

/// `EnvelopePlaintext::from_bytes`.
pub fn plaintext(data: &[u8]) {
    let read = EnvelopePlaintext::from_bytes(data);
    let rule = plaintext_rule(data);
    assert_eq!(
        read.as_ref().err().map(rule_name),
        rule.err(),
        "plaintext accepted or refused against the specification"
    );
    let Ok(plaintext) = read else {
        return;
    };
    assert_eq!(plaintext.to_bytes(), data, "plaintext does not round-trip");

    // Writing checks the same rules: the parts of a valid plaintext give it
    // back.
    let rebuilt = EnvelopePlaintext::new(
        plaintext.message_type(),
        plaintext.message_id(),
        plaintext.fragment(),
        *plaintext.data(),
    )
    .expect("the parts of a valid plaintext are valid");
    assert!(rebuilt == plaintext, "plaintext rebuilt from its parts");

    // Payload, docs/PROTOCOL.md §3.2: fragment i of a message of L bytes
    // carries bytes i × 419 to min(L, (i + 1) × 419) − 1. A parity fragment
    // gives its 419 bytes.
    let fragment = plaintext.fragment();
    let index = usize::from(fragment.index);
    let expected_len = if fragment.index < fragment.data_fragments {
        let len = fragment.message_len as usize;
        len.min((index + 1) * 419) - index * 419
    } else {
        419
    };
    assert_eq!(plaintext.payload(), &data[15..15 + expected_len], "payload");
}

/// Names of the reading rules of docs/PROTOCOL.md §3.3, as in the vectors.
fn rule_name(error: &PlaintextError) -> &'static str {
    match error {
        PlaintextError::Length(_) => "length",
        PlaintextError::Type(_) => "type",
        PlaintextError::FragmentCounts => "fragment_counts",
        PlaintextError::FragmentIndex => "fragment_index",
        PlaintextError::MessageLength => "message_length",
        PlaintextError::Padding => "padding",
    }
}

/// The reading rules of docs/PROTOCOL.md §3.3, in their order. Returns the
/// name of the first rule broken.
///
/// Layout (§3): type at 0, message id at 1, index at 9, k at 10, n at 11,
/// message length L on 3 bytes at 12, 419 data bytes at 15.
fn plaintext_rule(data: &[u8]) -> Result<(), &'static str> {
    const DATA: usize = 419;

    if data.len() != 434 {
        return Err("length");
    }
    if data[0] != 0x01 && data[0] != 0x02 {
        return Err("type");
    }
    let index = usize::from(data[9]);
    let k = usize::from(data[10]);
    let n = usize::from(data[11]);
    if !(1 <= k && k <= n && (k != 1 || n == 1)) {
        return Err("fragment_counts");
    }
    if index >= n {
        return Err("fragment_index");
    }
    let len = usize::from(data[12]) << 16 | usize::from(data[13]) << 8 | usize::from(data[14]);
    if len > k * DATA || (k >= 2 && len <= (k - 1) * DATA) {
        return Err("message_length");
    }
    if index == k - 1 {
        let used = len - (k - 1) * DATA;
        if data[15 + used..].iter().any(|&byte| byte != 0) {
            return Err("padding");
        }
    }
    Ok(())
}
