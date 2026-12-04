//! What a model's control words (S-5.23) are built from, read from its
//! GGUF header in one pass: the delimiter-shaped tokens of its vocabulary,
//! the special tokens its header names, and its chat template.
//!
//! The reader's limits stay: [`super::READ_LIMIT`] bytes in all, every
//! length checked against what is left, a token longer than
//! [`TOKEN_LIMIT`] bytes skipped without being read into memory, and at
//! most [`KEPT_LIMIT`] tokens kept.

use std::io::Read;
use std::path::Path;

use super::{Bad, KEY_LIMIT, Limited, STRING, TEMPLATE_LIMIT, open, start};

/// The most delimiter-shaped tokens kept.
pub(crate) const KEPT_LIMIT: usize = 20_000;

/// The longest token read (60 characters of up to 4 bytes, and two
/// delimiters); longer ones cannot be delimiter-shaped.
const TOKEN_LIMIT: u64 = 242;

/// The special tokens S-5.23's step 3 looks for: the template's variable
/// and the header keys that may hold its id, in the order tried.
const SPECIALS: [(&str, &[&str]); 7] = [
    ("bos_token", &["tokenizer.ggml.bos_token_id"]),
    ("eos_token", &["tokenizer.ggml.eos_token_id"]),
    (
        "pad_token",
        &[
            "tokenizer.ggml.padding_token_id",
            "tokenizer.ggml.pad_token_id",
        ],
    ),
    (
        "unk_token",
        &[
            "tokenizer.ggml.unknown_token_id",
            "tokenizer.ggml.unk_token_id",
        ],
    ),
    (
        "sep_token",
        &[
            "tokenizer.ggml.seperator_token_id",
            "tokenizer.ggml.separator_token_id",
        ],
    ),
    ("cls_token", &["tokenizer.ggml.cls_token_id"]),
    ("mask_token", &["tokenizer.ggml.mask_token_id"]),
];

/// What S-5.23 reads of a model file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Source {
    /// The vocabulary's delimiter-shaped tokens, in order, at most
    /// [`KEPT_LIMIT`].
    pub(crate) tokens: Vec<String>,
    /// The special tokens (`bos_token` and so on) whose id the header gives
    /// and that are delimiter-shaped.
    pub(crate) specials: Vec<(&'static str, String)>,
    /// `tokenizer.chat_template`, when text and within
    /// [`TEMPLATE_LIMIT`].
    pub(crate) template: Option<String>,
}

/// Whether the whole of `token` is `<` + 1 to 60 characters with no spaces
/// or angle brackets + `>`, or `[` + 1 to 40 characters with no spaces or
/// square brackets + `]` (S-5.23).
pub(crate) fn delimiter_shaped(token: &str) -> bool {
    let shaped = |open: char, close: char, most: usize| {
        let Some(inner) = token
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
        else {
            return false;
        };
        let length = inner.chars().count();
        (1..=most).contains(&length) && !inner.chars().any(|c| c == ' ' || c == open || c == close)
    };
    shaped('<', '>', 60) || shaped('[', ']', 40)
}

/// The control-word sources of the file at `path`; `None` when it is not a
/// file or not GGUF.
pub(crate) fn read_source(path: &Path) -> Option<Source> {
    source(open(path)?)
}

/// The control-word sources read from `source`; `None` when it is not
/// GGUF or its keys cannot all be read.
pub(crate) fn source(source: impl Read) -> Option<Source> {
    let (mut reader, _, key_count) = start(source)?;
    let mut found = Source::default();
    // The kept tokens with their places, and the ids the header names.
    let mut kept: Vec<(u64, String)> = Vec::new();
    let mut ids: Vec<(String, u64)> = Vec::new();
    for _ in 0..key_count {
        let key = reader.text(KEY_LIMIT).ok()?.unwrap_or_default();
        let kind = reader.u32().ok()?;
        if key == "tokenizer.ggml.tokens" && kind == super::ARRAY {
            kept = tokens(&mut reader).ok()?;
        } else if key == "tokenizer.chat_template" && kind == STRING {
            found.template = reader.text(TEMPLATE_LIMIT).ok()?;
        } else if let Some(super::Value::Number(number)) = reader.value(kind, 0).ok()?
            && key.starts_with("tokenizer.ggml.")
            && ids.len() < 64
        {
            ids.push((key, number));
        }
    }
    for (name, keys) in SPECIALS {
        let id = keys
            .iter()
            .find_map(|wanted| ids.iter().find(|(key, _)| key == wanted))
            .map(|(_, id)| *id);
        if let Some(id) = id
            && let Some((_, token)) = kept.iter().find(|(at, _)| *at == id)
        {
            found.specials.push((name, token.clone()));
        }
    }
    found.tokens = kept.into_iter().map(|(_, token)| token).collect();
    Some(found)
}

/// The delimiter-shaped tokens, with their places, of the string array
/// that follows (type, count, elements).
fn tokens(reader: &mut Limited<impl Read>) -> Result<Vec<(u64, String)>, Bad> {
    let kind = reader.u32()?;
    let count = reader.u64()?;
    if kind != STRING {
        // Not a vocabulary: skipped as any array is.
        if let Some(size) = super::fixed_size(kind) {
            reader.skip(count.checked_mul(size).ok_or(Bad)?)?;
            return Ok(Vec::new());
        }
        return Err(Bad);
    }
    let mut kept = Vec::new();
    for place in 0..count {
        if let Some(token) = reader.text(TOKEN_LIMIT)?
            && delimiter_shaped(&token)
            && kept.len() < KEPT_LIMIT
        {
            kept.push((place, token));
        }
    }
    Ok(kept)
}

#[cfg(test)]
#[path = "vocabulary-tests.rs"]
mod tests;
