//! `sha256` pins (S-18.37): the problems of S-2.4 a pin and the `source`
//! it pins can have, in a `[[local_model]]` entry, its
//! `[local_model.multimodal_projector]` (S-14.34) and its
//! `[local_model.speculative]` (S-15.30) tables, each prefixed
//! `local_model "<name>": `, a table's own after its name and a colon.
//!
//! A plain `http://` link is refused, even with a pin; an `https` link
//! needs a pin; a pin is 64 hexadecimal digits, any letter case, surrounding
//! spaces ignored (D-144); and a pin
//! beside an `org/repo:QUANT` source (one that is neither a link nor a file
//! on this computer) is refused, as Hugging Face's own checksums are used.
//! A projector's `source = "auto"` may carry a pin (the spec names no
//! problem for it). Values of the wrong kind were already reported and
//! removed ([`super::schema`]).

use toml::{Table, Value};

use super::problem::{Kept, Place, Problems};
use crate::download::link::is_link;

/// The tables inside an entry that may hold a `source` and a pin.
const TABLES: [&str; 2] = ["multimodal_projector", "speculative"];

/// Adds a problem to `problems` for each pin rule `document` breaks, each
/// entry named at its place as sent (`kept`).
pub(super) fn check(document: &Table, kept: &Kept, problems: &mut Problems) {
    let entries = document
        .get("local_model")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, entry)| Some((index, entry.as_table()?)));
    for (index, entry) in entries {
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let prefix = format!("local_model \"{name}\": ");
        let at: Place = kept.item("local_model", index);
        table(entry, (&prefix, &at), problems);
        for inner in TABLES {
            if let Some(found) = entry.get(inner).and_then(Value::as_table) {
                let place = at.clone().then(inner);
                table(found, (&format!("{prefix}{inner}: "), &place), problems);
            }
        }
    }
}

/// The problems of the `source` and `sha256` of `table` (found at
/// `place`), each after `prefix`.
fn table(table: &Table, (prefix, place): (&str, &Place), problems: &mut Problems) {
    let source_at = || place.clone().then("source");
    let pin_at = || place.clone().then("sha256");
    let source = table.get("source").and_then(Value::as_str);
    // Surrounding spaces are ignored, as the existing format accepts them
    // (D-144).
    let pin = table.get("sha256").and_then(Value::as_str).map(str::trim);
    if let Some(source) = source {
        let https = source
            .get(..8)
            .is_some_and(|head| head.eq_ignore_ascii_case("https://"));
        if is_link(source) && !https {
            problems.at(source_at(), format!(
                "{prefix}{source} is plain http; only https links with a sha256 pin may be downloaded"
            ));
        } else if https && pin.is_none() {
            problems.at(
                source_at(),
                format!("{prefix}an https source needs a sha256 pin"),
            );
        }
    }
    if let Some(pin) = pin {
        if pin.len() != 64 || !pin.chars().all(|c| c.is_ascii_hexdigit()) {
            problems.at(
                pin_at(),
                format!("{prefix}sha256 must be 64 hexadecimal digits"),
            );
        }
        if source.is_some_and(is_repo) {
            problems.at(pin_at(), format!(
                "{prefix}sha256 pins a link or a file; an org/repo:QUANT source is checked against Hugging Face's own checksums"
            ));
        }
    }
}

/// Whether `source` names a Hugging Face model rather than a link, a file
/// on this computer (S-9.8's locations and `.gguf` files) or the
/// projector's `"auto"`.
fn is_repo(source: &str) -> bool {
    !crate::download::is_path_or_link(source) && source != "auto"
}

#[cfg(test)]
#[path = "pins-tests.rs"]
mod tests;
