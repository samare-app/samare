// SPDX-License-Identifier: GPL-3.0-or-later

//! Seeds: the inputs a run starts from.
//!
//! They are built at each run and never committed. The packet seeds come
//! from the test vectors of `docs/vectors/`, valid and invalid alike. The
//! contact card seeds come from cards made with fixed keys. The first one is
//! the version 1 vector of `core/samare-core/src/contact_card.rs`.

use std::fs;
use std::path::{Path, PathBuf};

use samare_core::contact_card::{ContactCard, Nickname};
use samare_core::identity::{Identity, SECRET_LENGTH};
use serde_json::Value;

/// Seeds of a target, in a stable order. Empty for an unknown target.
pub fn seeds(target: &str) -> Vec<Vec<u8>> {
    match target {
        "contact_card_bytes" => cards().iter().map(ContactCard::to_bytes).collect(),
        "contact_card_link" => cards().iter().map(|card| card.to_link().into()).collect(),
        "packet_header" => {
            let headers = vector_fields("header");
            // Each header also starts a packet with an all-zero body.
            let packets = headers.iter().map(|header| {
                let mut packet = header.clone();
                packet.resize(header.len() + 450, 0);
                packet
            });
            headers.iter().cloned().chain(packets).collect()
        }
        "plaintext" => vector_fields("plaintext"),
        _ => Vec::new(),
    }
}

/// Cards with fixed keys and nicknames of every base64 tail length.
fn cards() -> Vec<ContactCard> {
    let nicknames = ["Lou", "L", "Lo", "Zoé 🌱", &"a".repeat(64)];
    nicknames
        .iter()
        .zip(1u8..)
        .map(|(nickname, byte)| {
            let identity = Identity::from_secret_bytes(&[byte; SECRET_LENGTH]);
            let nickname = Nickname::new(nickname).expect("seed nickname is valid");
            ContactCard::new(identity.public(), nickname)
        })
        .collect()
}

/// Directory of the protocol test vectors.
fn vectors_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/vectors")
}

/// Every hexadecimal string stored under `key`, in every vector file.
fn vector_fields(key: &str) -> Vec<Vec<u8>> {
    let dir = vectors_dir();
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()))
        .map(|entry| entry.expect("vector directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();

    let mut fields = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", file.display()));
        let json: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("invalid JSON in {}: {error}", file.display()));
        collect(&json, key, &mut fields);
    }
    fields
}

fn collect(value: &Value, key: &str, out: &mut Vec<Vec<u8>>) {
    match value {
        Value::Object(object) => {
            for (name, value) in object {
                match value {
                    Value::String(hex) if name == key => out.push(decode_hex(hex)),
                    _ => collect(value, key, out),
                }
            }
        }
        Value::Array(values) => values.iter().for_each(|value| collect(value, key, out)),
        _ => {}
    }
}

fn decode_hex(hex: &str) -> Vec<u8> {
    assert!(
        hex.len().is_multiple_of(2),
        "odd hexadecimal length in a vector"
    );
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hexadecimal in a vector"))
        .collect()
}
