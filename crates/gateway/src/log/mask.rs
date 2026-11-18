//! Hiding keys in log lines (S-3.15, S-21.11 to S-21.13, S-21.26).
//!
//! Every line is passed through these rules in order, each replacing what it
//! finds with [`REDACTED`]: the Gateway's own key and other known secrets by
//! their exact value; quoted name-value pairs (S-21.12); the password in an
//! address, the value after `Bearer `, after a key option, and after a key
//! name (S-21.11); then the well-known key shapes (S-21.13, S-21.26).
//! Matching works on ASCII bytes only, so a line is only ever cut where a
//! character starts.

/// What a hidden value is replaced by.
pub(crate) const REDACTED: &str = "<redacted>";

/// Names whose quoted value is hidden (S-21.12), each optionally starting
/// `x-`.
const QUOTED_NAMES: &[&str] = &[
    "api_key",
    "api-key",
    "apikey",
    "access_token",
    "hf_token",
    "token",
    "secret",
    "password",
    "passwd",
    "authorization",
    "cookie",
];

/// Options whose value is hidden (S-21.11).
const OPTIONS: &[&str] = &[
    "--api-key",
    "--hf-token",
    "--token",
    "--password",
    "--secret",
];

/// Names whose `name=value` or `name: value` is hidden (S-21.11).
const NAMES: &[&str] = &[
    "api_key",
    "access_token",
    "token",
    "secret",
    "password",
    "passwd",
    "authorization",
    "cookie",
    "sig",
];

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
];

/// How many key characters must follow a prefix.
const MIN_KEY_RUN: usize = 16;

/// Hides keys in `line`; `secrets` are hidden wherever their exact value
/// appears.
pub(crate) fn mask(line: &str, secrets: &[String]) -> String {
    let mut text = line.to_owned();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        if text.contains(secret.as_str()) {
            text = text.replace(secret.as_str(), REDACTED);
        }
    }
    let rules: [Rule; 6] = [
        quoted_pair,
        address_password,
        after_bearer,
        after_option,
        after_name,
        key_shape,
    ];
    for rule in rules {
        text = rewrite(&text, rule);
    }
    text
}

/// A rule: given a line's bytes and a position, the span `(start, end)` to
/// hide, with `start` at or after the position and `end` after `start`, or
/// `None`.
type Rule = fn(&[u8], usize) -> Option<(usize, usize)>;

/// Runs `rule` at every position of `text`.
fn rewrite(text: &str, rule: Rule) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match rule(bytes, at) {
            Some((start, end)) if start >= at && end > start && end <= bytes.len() => {
                out.extend_from_slice(&bytes[at..start]);
                out.extend_from_slice(REDACTED.as_bytes());
                at = end;
            }
            _ => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// Whether `bytes` at `at` starts with `word`, letter case ignored.
fn starts_with_ignoring_case(bytes: &[u8], at: usize, word: &str) -> bool {
    bytes
        .get(at..at + word.len())
        .is_some_and(|part| part.eq_ignore_ascii_case(word.as_bytes()))
}

/// Whether the byte before `at` cannot be part of a word (so a name starts
/// at `at`): the start of the line, or anything but a letter or digit.
fn starts_word(bytes: &[u8], at: usize) -> bool {
    at == 0 || !bytes[at - 1].is_ascii_alphanumeric()
}

/// Whether `byte` may be part of a key (S-21.13): a letter, digit, `_` or
/// `-`.
fn is_key_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// The end of the run of bytes from `start` that `keep` accepts.
fn run_end(bytes: &[u8], start: usize, keep: impl Fn(u8) -> bool) -> usize {
    let mut end = start;
    while end < bytes.len() && keep(bytes[end]) {
        end += 1;
    }
    end
}

/// The position after any spaces or tabs from `at`.
fn skip_blanks(bytes: &[u8], at: usize) -> usize {
    run_end(bytes, at, |byte| byte == b' ' || byte == b'\t')
}

/// S-21.12: `"name": "value"` (or with single quotes) for a key name; the
/// value inside its quotes, backslash escapes allowed.
fn quoted_pair(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let quote = *bytes.get(at)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let name_end = run_end(bytes, at + 1, is_key_char);
    if bytes.get(name_end) != Some(&quote) {
        return None;
    }
    let name = bytes[at + 1..name_end].to_ascii_lowercase();
    let name = name.strip_prefix(b"x-").unwrap_or(&name);
    if !QUOTED_NAMES.iter().any(|known| known.as_bytes() == name) {
        return None;
    }
    let colon = skip_blanks(bytes, name_end + 1);
    if bytes.get(colon) != Some(&b':') {
        return None;
    }
    let open = skip_blanks(bytes, colon + 1);
    if bytes.get(open) != Some(&quote) {
        return None;
    }
    let start = open + 1;
    let end = closing_quote(bytes, start, quote)?;
    (end > start).then_some((start, end))
}

/// The position of the `quote` that closes a value starting at `start`,
/// backslash escapes allowed, or `None` when the line ends first.
fn closing_quote(bytes: &[u8], start: usize, quote: u8) -> Option<usize> {
    let mut end = start;
    while end < bytes.len() {
        match bytes[end] {
            b'\\' => end += 2,
            byte if byte == quote => return Some(end),
            _ => end += 1,
        }
    }
    None
}

/// S-21.11: the password in `<user>:<password>@` inside an address.
fn address_password(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if bytes.get(at..at + 3) != Some(b"://") {
        return None;
    }
    let start = at + 3;
    let end = run_end(bytes, start, |byte| {
        !matches!(byte, b'/' | b'?' | b'#' | b'"' | b'\'' | b'<' | b'>')
            && !byte.is_ascii_whitespace()
    });
    let authority = &bytes[start..end];
    let at_sign = authority.iter().rposition(|&byte| byte == b'@')?;
    let colon = authority[..at_sign].iter().position(|&byte| byte == b':')?;
    let password = (start + colon + 1, start + at_sign);
    (password.1 > password.0).then_some(password)
}

/// The end of a value from `start`: up to white space, `&`, `,`, `;` or a
/// quote.
fn value_end(bytes: &[u8], start: usize) -> usize {
    run_end(bytes, start, |byte| {
        !byte.is_ascii_whitespace() && !matches!(byte, b'&' | b',' | b';' | b'"' | b'\'')
    })
}

/// S-21.11: the value after `Bearer `.
fn after_bearer(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if !starts_word(bytes, at) || !starts_with_ignoring_case(bytes, at, "bearer") {
        return None;
    }
    let start = skip_blanks(bytes, at + "bearer".len());
    if start == at + "bearer".len() {
        return None;
    }
    let end = value_end(bytes, start);
    (end > start).then_some((start, end))
}

/// S-21.11: the value after `--api-key` and the other key options, written
/// after a space or `=`.
fn after_option(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let option = OPTIONS
        .iter()
        .find(|option| starts_with_ignoring_case(bytes, at, option))?;
    let after = at + option.len();
    let start = match bytes.get(after) {
        Some(b'=') => skip_blanks(bytes, after + 1),
        Some(b' ' | b'\t') => skip_blanks(bytes, after),
        _ => return None,
    };
    let end = run_end(bytes, start, |byte| !byte.is_ascii_whitespace());
    (end > start).then_some((start, end))
}

/// S-21.11: the value of a key name written `name=value` or `name: value`.
/// For `authorization`, a scheme word and the credentials after it are both
/// hidden.
fn after_name(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if !starts_word(bytes, at) {
        return None;
    }
    let name = NAMES
        .iter()
        .find(|name| starts_with_ignoring_case(bytes, at, name))?;
    let after = at + name.len();
    let start = match bytes.get(after) {
        Some(b'=') => after + 1,
        Some(b':') => skip_blanks(bytes, after + 1),
        _ => return None,
    };
    // The owner's decision (PLAN.md, 2026-11-18, "Quoted secrets in the
    // log"): a value that starts with a quote is hidden up to its closing
    // quote (or the end of the line), keeping both quotes; an empty quoted
    // value is left alone.
    if let Some(&quote) = bytes
        .get(start)
        .filter(|&&byte| byte == b'"' || byte == b'\'')
    {
        let inner = start + 1;
        let end = closing_quote(bytes, inner, quote).unwrap_or(bytes.len());
        return (end > inner).then_some((inner, end));
    }
    let mut end = value_end(bytes, start);
    if end == start {
        return None;
    }
    let scheme = &bytes[start..end];
    if *name == "authorization"
        && scheme.iter().all(u8::is_ascii_alphabetic)
        && bytes.get(end) == Some(&b' ')
    {
        let credentials = value_end(bytes, end + 1);
        if credentials > end + 1 {
            end = credentials;
        }
    }
    Some((start, end))
}

/// S-21.13 and S-21.26: a well-known key shape starting at `at`.
fn key_shape(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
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
        return web_token(bytes, at);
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

#[cfg(test)]
#[path = "mask-tests.rs"]
mod tests;
