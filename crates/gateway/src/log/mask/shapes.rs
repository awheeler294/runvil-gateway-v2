//! Well-known key shapes hidden in log lines (S-21.13, S-21.26), split
//! from [`super`] to keep files short.

use super::{is_key_char, run_end};

/// Key prefixes followed by at least 16 key characters (S-21.13, S-21.26),
/// longest first where one starts another.
const PREFIXES: &[&str] = &[
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "glpat-",
    "hf_",
    "sk-",
    "gsk_",
    "xai-",
    NAMED_KEY,
];

/// The Gateway's own named keys (S-3.16): `rvgw-` and 48 hexadecimal
/// digits. The Gateway keeps only their hash, so it hides them by their
/// shape (proposed decision 2 of PLAN-27.md).
const NAMED_KEY: &str = "rvgw-";

/// A named key at `at`, for the places that otherwise hide keys by their
/// value only (the request monitor).
pub(super) fn named_key(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    bytes[at..]
        .starts_with(NAMED_KEY.as_bytes())
        .then(|| min_run(bytes, at, at + NAMED_KEY.len()))
        .flatten()
}

/// How many key characters must follow a prefix.
const MIN_KEY_RUN: usize = 16;

/// What one line's reading has learnt so far: before which place no web
/// token can start. A web token's first part runs to the end of its run of
/// key characters, so every `eyJ` inside the same run reaches the same
/// parts: when one fails, the others do too, and are not read again.
#[derive(Debug, Default)]
pub(super) struct Seen {
    no_token_before: usize,
}

/// S-21.13 and S-21.26: a well-known key shape starting at `at`, the
/// places of one line asked in order with the same `seen`.
pub(super) fn key_shape(bytes: &[u8], at: usize, seen: &mut Seen) -> Option<(usize, usize)> {
    let rest = &bytes[at..];
    for prefix in PREFIXES {
        if rest.starts_with(prefix.as_bytes()) {
            return min_run(bytes, at, at + prefix.len());
        }
    }
    if rest.starts_with(b"xox")
        && rest.get(3).is_some_and(u8::is_ascii_alphabetic)
        && rest.get(4) == Some(&b'-')
    {
        return min_run(bytes, at, at + 5);
    }
    if rest.starts_with(b"AIza") {
        return fixed_run(bytes, at, at + 4, 35, is_key_char);
    }
    if rest.starts_with(b"AKIA") || rest.starts_with(b"ASIA") {
        return fixed_run(bytes, at, at + 4, 16, |byte| {
            byte.is_ascii_uppercase() || byte.is_ascii_digit()
        });
    }
    if rest.starts_with(b"eyJ") {
        if at < seen.no_token_before {
            return None;
        }
        let found = web_token(bytes, at);
        if found.is_none() {
            seen.no_token_before = run_end(bytes, at, is_key_char);
        }
        return found;
    }
    None
}

/// A prefix at `at` followed, from `start`, by at least [`MIN_KEY_RUN`] key
/// characters, taken to the end of the run.
fn min_run(bytes: &[u8], at: usize, start: usize) -> Option<(usize, usize)> {
    let end = run_end(bytes, start, is_key_char);
    (end - start >= MIN_KEY_RUN).then_some((at, end))
}

/// A prefix at `at` followed, from `start`, by exactly `length` characters
/// `keep` accepts.
fn fixed_run(
    bytes: &[u8],
    at: usize,
    start: usize,
    length: usize,
    keep: impl Fn(u8) -> bool,
) -> Option<(usize, usize)> {
    let part = bytes.get(start..start + length)?;
    part.iter()
        .all(|&byte| keep(byte))
        .then_some((at, start + length))
}

/// A JSON web token at `at`: three base64url parts joined by `.`.
fn web_token(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut end = at;
    for part in 0..3 {
        if part > 0 {
            if bytes.get(end) != Some(&b'.') {
                return None;
            }
            end += 1;
        }
        let part_end = run_end(bytes, end, is_key_char);
        if part_end == end {
            return None;
        }
        end = part_end;
    }
    Some((at, end))
}
