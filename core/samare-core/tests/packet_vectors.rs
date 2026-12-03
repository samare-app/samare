// SPDX-License-Identifier: GPL-3.0-or-later

//! Test vectors of the clear header and the envelope plaintext.
//!
//! `vectors_match_the_code` reads `docs/vectors/packet-header.json` and
//! checks that the code writes the same bytes and reads the same fields.
//!
//! When the format changes on purpose, regenerate the file and review the
//! diff before committing it:
//!
//! ```text
//! cargo test -p samare-core --test packet_vectors -- --ignored regenerate
//! ```

use samare_core::packet::sizes::{FRAGMENT_DATA_LEN, MAX_MESSAGE_LEN, PACKET_ID_LEN, TAG_LEN};
use samare_core::packet::{
    EnvelopePlaintext, FragmentInfo, Header, MessageId, MessageType, PROTOCOL_VERSION, PacketError,
    PacketId, PlaintextError, RecipientTag, Window, WindowOffset,
};
use serde_json::{Value, json};

const VECTORS: &str = include_str!("../../../docs/vectors/packet-header.json");
const VECTORS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/vectors/packet-header.json"
);

/// 2026-12-03T09:41:27Z
const SAMPLE_TIME: u64 = 1_796_290_887;

// Plaintext field offsets, for the invalid vectors.
const TYPE: usize = 0;
const INDEX: usize = 9;
const DATA_FRAGMENTS: usize = 10;
const TOTAL_FRAGMENTS: usize = 11;
const MESSAGE_LEN: usize = 12;

#[test]
fn vectors_match_the_code() {
    let vectors: Value = serde_json::from_str(VECTORS).expect("valid JSON");
    assert_eq!(
        number(&vectors["protocol_version"]),
        u64::from(PROTOCOL_VERSION)
    );

    for case in array(&vectors["windows"]) {
        let offset = WindowOffset::new(u16::try_from(number(&case["offset"])).unwrap()).unwrap();
        let window = Window::at(number(&case["unix_seconds"]), offset);
        assert_eq!(
            u64::from(window.number()),
            number(&case["window"]),
            "{case}"
        );
    }

    for case in array(&vectors["headers"]) {
        let mut header = Header::new(
            u8::try_from(number(&case["ttl"])).unwrap(),
            Window::from_number(u32::try_from(number(&case["window"])).unwrap()),
            PacketId::from_bytes(fixed(&case["packet_id"])),
            RecipientTag::from_bytes(fixed(&case["tag"])),
        );
        let bytes = hex(&case["header"]);
        assert_eq!(header.to_bytes().to_vec(), bytes, "{case}");
        assert_eq!(Header::from_bytes(&bytes).unwrap(), header, "{case}");
        assert_eq!(
            header.associated_data().to_vec(),
            hex(&case["associated_data"])
        );
        let decremented = header.decrement_ttl().map(u64::from);
        assert_eq!(decremented, case["ttl_after_decrement"].as_u64(), "{case}");
    }

    for case in array(&vectors["invalid_headers"]) {
        let error = Header::from_bytes(&hex(&case["header"])).unwrap_err();
        assert_eq!(header_error(&error), text(&case["error"]), "{case}");
    }

    for case in array(&vectors["plaintexts"]) {
        let byte = u8::try_from(number(&case["type"])).unwrap();
        let fragment = FragmentInfo {
            index: u8::try_from(number(&case["fragment_index"])).unwrap(),
            data_fragments: u8::try_from(number(&case["data_fragments"])).unwrap(),
            total_fragments: u8::try_from(number(&case["total_fragments"])).unwrap(),
            message_len: u32::try_from(number(&case["message_length"])).unwrap(),
        };
        let plaintext = EnvelopePlaintext::new(
            MessageType::from_byte(byte).unwrap(),
            MessageId::from_bytes(fixed(&case["message_id"])),
            fragment,
            padded(&hex(&case["data"])),
        )
        .unwrap();
        let bytes = hex(&case["plaintext"]);
        assert_eq!(plaintext.to_bytes().to_vec(), bytes, "{case}");
        let read = EnvelopePlaintext::from_bytes(&bytes).unwrap();
        assert_eq!(read, plaintext, "{case}");
        assert_eq!(read.payload(), hex(&case["data"]), "{case}");
    }

    for case in array(&vectors["invalid_plaintexts"]) {
        let error = EnvelopePlaintext::from_bytes(&hex(&case["plaintext"])).unwrap_err();
        assert_eq!(plaintext_error(&error), text(&case["error"]), "{case}");
    }
}

#[test]
#[ignore = "rewrites docs/vectors/packet-header.json"]
fn regenerate() {
    let mut json = serde_json::to_string_pretty(&generate()).unwrap();
    json.push('\n');
    std::fs::write(VECTORS_PATH, json).unwrap();
}

fn generate() -> Value {
    json!({
        "description": "Samare packet format: clear header and envelope plaintext. \
            Integers are big-endian, byte strings are hexadecimal. \
            Plaintext data is given without its zero padding up to 419 bytes. \
            Specified in docs/PROTOCOL.md.",
        "protocol_version": PROTOCOL_VERSION,
        "windows": windows(),
        "headers": headers(),
        "invalid_headers": invalid_headers(),
        "plaintexts": plaintexts().iter().map(|(comment, p)| plaintext_case(comment, p)).collect::<Vec<_>>(),
        "invalid_plaintexts": invalid_plaintexts(),
    })
}

fn windows() -> Vec<Value> {
    [
        (0, 0),
        (899, 0),
        (900, 0),
        (900, 1),
        (10, 899),
        (SAMPLE_TIME, 0),
        (SAMPLE_TIME, 687),
        (SAMPLE_TIME, 688),
        (SAMPLE_TIME, 899),
    ]
    .iter()
    .map(|&(unix_seconds, offset)| {
        let window = Window::at(unix_seconds, WindowOffset::new(offset).unwrap());
        json!({
            "unix_seconds": unix_seconds,
            "offset": offset,
            "window": window.number(),
        })
    })
    .collect()
}

fn sample_header(ttl: u8, window: u32, id: [u8; PACKET_ID_LEN], tag: [u8; TAG_LEN]) -> Header {
    Header::new(
        ttl,
        Window::from_number(window),
        PacketId::from_bytes(id),
        RecipientTag::from_bytes(tag),
    )
}

fn sample_headers() -> Vec<(&'static str, Header)> {
    let sample_window = Window::at(SAMPLE_TIME, WindowOffset::new(0).unwrap()).number();
    vec![
        (
            "ordinary header",
            sample_header(
                7,
                sample_window,
                std::array::from_fn(|i| u8::try_from(i).unwrap()),
                [0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7],
            ),
        ),
        (
            "TTL 0: still readable, cannot be decremented",
            sample_header(0, 0, [0xff; PACKET_ID_LEN], [0; TAG_LEN]),
        ),
        (
            "largest TTL and window",
            sample_header(
                u8::MAX,
                u32::MAX,
                [0x5a; PACKET_ID_LEN],
                [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef],
            ),
        ),
    ]
}

fn headers() -> Vec<Value> {
    sample_headers()
        .into_iter()
        .map(|(comment, header)| {
            let mut relayed = header;
            json!({
                "comment": comment,
                "ttl": header.ttl(),
                "window": header.window().number(),
                "packet_id": to_hex(header.id().as_bytes()),
                "tag": to_hex(header.tag().as_bytes()),
                "header": to_hex(&header.to_bytes()),
                "associated_data": to_hex(&header.associated_data()),
                "ttl_after_decrement": relayed.decrement_ttl(),
            })
        })
        .collect()
}

fn invalid_headers() -> Vec<Value> {
    let valid = sample_headers()[0].1.to_bytes();
    let with_version = |version: u8| {
        let mut bytes = valid;
        bytes[0] = version;
        bytes.to_vec()
    };
    let mut longer = valid.to_vec();
    longer.push(0);
    [
        ("version 0", with_version(0), "version"),
        ("version 2", with_version(2), "version"),
        ("29 bytes", valid[..valid.len() - 1].to_vec(), "length"),
        ("31 bytes", longer, "length"),
    ]
    .iter()
    .map(|(comment, bytes, error)| {
        json!({ "comment": comment, "header": to_hex(bytes), "error": error })
    })
    .collect()
}

fn plaintext(
    message_type: MessageType,
    fragment: (u8, u8, u8, usize),
    data: &[u8],
) -> EnvelopePlaintext {
    let (index, data_fragments, total_fragments, message_len) = fragment;
    EnvelopePlaintext::new(
        message_type,
        MessageId::from_bytes([0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe]),
        FragmentInfo {
            index,
            data_fragments,
            total_fragments,
            message_len: u32::try_from(message_len).unwrap(),
        },
        padded(data),
    )
    .unwrap()
}

fn plaintexts() -> Vec<(&'static str, EnvelopePlaintext)> {
    let full: Vec<u8> = (0..FRAGMENT_DATA_LEN)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    let tail: Vec<u8> = (0..10u8).map(|i| 0xc0 | i).collect();
    let parity = vec![0xee; FRAGMENT_DATA_LEN];
    let three = 2 * FRAGMENT_DATA_LEN + tail.len();
    vec![
        (
            "single fragment, ordinary Olm message",
            plaintext(MessageType::OlmMessage, (0, 1, 1, 5), b"hello"),
        ),
        (
            "single fragment, initial Olm message",
            plaintext(MessageType::OlmPreKey, (0, 1, 1, 7), b"pre-key"),
        ),
        (
            "empty message",
            plaintext(MessageType::OlmMessage, (0, 1, 1, 0), b""),
        ),
        (
            "single fragment, full",
            plaintext(MessageType::OlmMessage, (0, 1, 1, FRAGMENT_DATA_LEN), &full),
        ),
        (
            "first of 3 data fragments, 1 parity fragment",
            plaintext(MessageType::OlmMessage, (0, 3, 4, three), &full),
        ),
        (
            "last data fragment, 10 bytes then padding",
            plaintext(MessageType::OlmMessage, (2, 3, 4, three), &tail),
        ),
        (
            "parity fragment: no padding check",
            plaintext(MessageType::OlmMessage, (3, 3, 4, three), &parity),
        ),
        (
            "longest message the format allows",
            plaintext(
                MessageType::OlmMessage,
                (254, 255, 255, MAX_MESSAGE_LEN),
                &full,
            ),
        ),
    ]
}

fn plaintext_case(comment: &str, plaintext: &EnvelopePlaintext) -> Value {
    let fragment = plaintext.fragment();
    json!({
        "comment": comment,
        "type": plaintext.message_type().to_byte(),
        "message_id": to_hex(plaintext.message_id().as_bytes()),
        "fragment_index": fragment.index,
        "data_fragments": fragment.data_fragments,
        "total_fragments": fragment.total_fragments,
        "message_length": fragment.message_len,
        "data": to_hex(plaintext.payload()),
        "plaintext": to_hex(&plaintext.to_bytes()),
    })
}

fn invalid_plaintexts() -> Vec<Value> {
    let samples = plaintexts();
    let single = samples[0].1.to_bytes();
    let last = samples[5].1.to_bytes();
    let parity = samples[6].1.to_bytes();
    let change = |bytes: &[u8], changes: &[(usize, u8)]| {
        let mut bytes = bytes.to_vec();
        for &(at, value) in changes {
            bytes[at] = value;
        }
        bytes
    };
    let length = |len: u32| {
        let [_, a, b, c] = len.to_be_bytes();
        [(MESSAGE_LEN, a), (MESSAGE_LEN + 1, b), (MESSAGE_LEN + 2, c)]
    };
    let last_byte = single.len() - 1;
    [
        ("type 0", change(&single, &[(TYPE, 0)]), "type"),
        ("type 3, Megolm, reserved", change(&single, &[(TYPE, 3)]), "type"),
        ("type 4, contact request", change(&single, &[(TYPE, 4)]), "type"),
        ("unknown type 5", change(&single, &[(TYPE, 5)]), "type"),
        ("k = 0", change(&single, &[(DATA_FRAGMENTS, 0), (TOTAL_FRAGMENTS, 0)]), "fragment_counts"),
        ("n < k", change(&last, &[(TOTAL_FRAGMENTS, 2)]), "fragment_counts"),
        ("k = 1 with a parity fragment", change(&single, &[(TOTAL_FRAGMENTS, 2)]), "fragment_counts"),
        ("index = n", change(&parity, &[(INDEX, 4)]), "fragment_index"),
        ("k = 1, 420 bytes", change(&single, &length(420)), "message_length"),
        ("k = 3, 838 bytes: fits in 2 fragments", change(&parity, &length(838)), "message_length"),
        ("k = 3, 1258 bytes", change(&parity, &length(1258)), "message_length"),
        ("non-zero last byte after the message", change(&single, &[(last_byte, 1)]), "padding"),
        ("non-zero byte right after the message", change(&last, &[(15 + 10, 1)]), "padding"),
        ("433 bytes", single[..last_byte].to_vec(), "length"),
    ]
    .iter()
    .map(|(comment, bytes, error)| {
        json!({ "comment": comment, "plaintext": to_hex(bytes), "error": error })
    })
    .collect()
}

fn header_error(error: &PacketError) -> &'static str {
    match error {
        PacketError::Length { .. } => "length",
        PacketError::Version(_) => "version",
        PacketError::Random => "random",
    }
}

fn plaintext_error(error: &PlaintextError) -> &'static str {
    match error {
        PlaintextError::Length(_) => "length",
        PlaintextError::Type(_) => "type",
        PlaintextError::FragmentCounts => "fragment_counts",
        PlaintextError::FragmentIndex => "fragment_index",
        PlaintextError::MessageLength => "message_length",
        PlaintextError::Padding => "padding",
    }
}

fn padded(payload: &[u8]) -> [u8; FRAGMENT_DATA_LEN] {
    let mut data = [0u8; FRAGMENT_DATA_LEN];
    data[..payload.len()].copy_from_slice(payload);
    data
}

fn array(value: &Value) -> &Vec<Value> {
    value.as_array().expect("array")
}

fn number(value: &Value) -> u64 {
    value.as_u64().expect("unsigned integer")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("string")
}

fn fixed<const N: usize>(value: &Value) -> [u8; N] {
    hex(value)
        .try_into()
        .expect("byte string of the right length")
}

fn hex(value: &Value) -> Vec<u8> {
    let text = text(value);
    assert!(text.len().is_multiple_of(2), "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex digit"))
        .collect()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
