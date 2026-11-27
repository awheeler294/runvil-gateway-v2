//! Quant labels and the preferred quant (S-9.14), as the version list
//! (S-17.16, S-17.17), the helper-file rule (S-15.29) and forgiving names
//! (S-9.13, every library model's label) read them.
//!
//! A quant, in any letter case: an optional `UD-`, then one of `MXFP…` or
//! `NVFP…` (only at the end of the name), `IQ<n>_…`, `TQ<n>_<n>`,
//! `Q<n>_K_…`, `Q<n>_<n>`, `Q<n>_K`, `BF16`, `F16`, `F32`, with a
//! bits-per-weight suffix such as `-3.53bpw` kept with it. It starts at the
//! start of the text or after one of `-`, `_`, `.`, `/`, `\` or a space,
//! and ends at the end or before one of `-`, `.`, `/` or `\`; `…` is any
//! run of letters, digits and `_`. "Looks like a quant" is for forgiving
//! names (S-9.13).

/// The preferred quants, best first (S-9.14).
const RANKING: &[&str] = &[
    "UD-Q4_K_XL",
    "UD-Q4_K_L",
    "UD-Q5_K_XL",
    "UD-Q3_K_XL",
    "UD-Q6_K_XL",
    "UD-Q6_K_S",
    "UD-Q8_K_XL",
    "UD-Q2_K_XL",
    "UD-IQ4_NL",
    "UD-IQ4_XS",
    "UD-IQ3_S",
    "UD-IQ3_XXS",
    "UD-IQ2_M",
    "UD-IQ2_XXS",
    "UD-IQ1_M",
    "UD-IQ1_S",
    "Q4_K_M",
    "Q4_K_S",
    "Q5_K_M",
    "Q5_K_S",
    "Q6_K",
    "Q8_0",
    "Q3_K_M",
    "Q3_K_L",
    "Q3_K_S",
    "Q2_K",
    "Q2_K_L",
    "IQ4_NL",
    "IQ4_XS",
    "IQ3_M",
    "IQ3_XXS",
    "IQ2_M",
    "IQ1_M",
    "F16",
    "BF16",
    "F32",
];

/// The full-precision formats, which a label avoids when it can.
const FLOATS: [&str; 3] = ["BF16", "F16", "F32"];

/// A quant found in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    /// The quant as the text spells it.
    text: String,
    /// Whether it is `BF16`, `F16` or `F32` (with or without `UD-`).
    float: bool,
}

/// The end of `literal` (any letter case) at `at` in `text`.
fn literal(text: &[u8], at: usize, literal: &str) -> Option<usize> {
    let end = at.checked_add(literal.len())?;
    text.get(at..end)
        .filter(|found| found.eq_ignore_ascii_case(literal.as_bytes()))
        .map(|_| end)
}

/// The end of one or more digits at `at`.
fn digits(text: &[u8], at: usize) -> Option<usize> {
    let end = at
        + text[at.min(text.len())..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
    (end > at).then_some(end)
}

/// The end of a run of letters, digits and `_` at `at`, empty or not.
fn rest(text: &[u8], at: usize) -> usize {
    at + text[at.min(text.len())..]
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
        .count()
}

/// The end of a run of letters, digits and `_` at `at` that is not empty.
fn some_rest(text: &[u8], at: usize) -> Option<usize> {
    let end = rest(text, at);
    (end > at).then_some(end)
}

/// Whether a quant may start at `at`.
fn starts(text: &[u8], at: usize) -> bool {
    at == 0 || matches!(text[at - 1], b'-' | b'_' | b'.' | b'/' | b'\\' | b' ')
}

/// Whether a quant may end at `at`.
fn ends(text: &[u8], at: usize) -> bool {
    at == text.len() || matches!(text[at], b'-' | b'.' | b'/' | b'\\')
}

/// The end of a bits-per-weight suffix (`-<n>bpw` or `-<n>.<n>bpw`) at
/// `at`, if there is one.
fn bpw(text: &[u8], at: usize) -> Option<usize> {
    let mut end = digits(text, literal(text, at, "-")?)?;
    if let Some(dot) = literal(text, end, ".") {
        end = digits(text, dot)?;
    }
    literal(text, end, "bpw")
}

/// The ends of the quant forms that start at `at` (no `UD-`), longest
/// forms first, and whether each is a float.
fn forms(text: &[u8], at: usize) -> Vec<(usize, bool)> {
    let whole = |end: Option<usize>| end.filter(|end| *end == text.len());
    let q = literal(text, at, "q").and_then(|after| digits(text, after));
    [
        (
            whole(literal(text, at, "mxfp").map(|end| rest(text, end))),
            false,
        ),
        (
            whole(literal(text, at, "nvfp").map(|end| rest(text, end))),
            false,
        ),
        (
            literal(text, at, "iq")
                .and_then(|end| digits(text, end))
                .and_then(|end| literal(text, end, "_"))
                .and_then(|end| some_rest(text, end)),
            false,
        ),
        (
            literal(text, at, "tq")
                .and_then(|end| digits(text, end))
                .and_then(|end| literal(text, end, "_"))
                .and_then(|end| digits(text, end)),
            false,
        ),
        (
            q.and_then(|end| literal(text, end, "_k_"))
                .and_then(|end| some_rest(text, end)),
            false,
        ),
        (
            q.and_then(|end| literal(text, end, "_"))
                .and_then(|end| digits(text, end)),
            false,
        ),
        (q.and_then(|end| literal(text, end, "_k")), false),
        (literal(text, at, "bf16"), true),
        (literal(text, at, "f16"), true),
        (literal(text, at, "f32"), true),
    ]
    .into_iter()
    .filter_map(|(end, float)| end.map(|end| (end, float)))
    .collect()
}

/// The quant starting at `at`, with its end.
fn quant_at(text: &[u8], at: usize) -> Option<(usize, bool)> {
    let core = literal(text, at, "ud-").unwrap_or(at);
    let try_from = |core: usize| {
        forms(text, core).into_iter().find_map(|(end, float)| {
            let end = bpw(text, end).filter(|end| ends(text, *end)).unwrap_or(end);
            ends(text, end).then_some((end, float))
        })
    };
    try_from(core).or_else(|| (core != at).then(|| try_from(at)).flatten())
}

/// Every quant in `text`, left to right.
fn quants(text: &str) -> Vec<Found> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if starts(bytes, at)
            && let Some((end, float)) = quant_at(bytes, at)
        {
            found.push(Found {
                text: text[at..end].to_owned(),
                float,
            });
            at = end;
        } else {
            at += 1;
        }
    }
    found
}

/// The first quant in `text`, preferring one that is not a float.
fn first_quant(text: &str) -> Option<String> {
    let found = quants(text);
    found
        .iter()
        .find(|quant| !quant.float)
        .or_else(|| found.first())
        .map(|quant| quant.text.clone())
}

/// Whether `text` holds a quant as a whole word, in any letter case.
pub(crate) fn has_quant(text: &str) -> bool {
    !quants(text).is_empty()
}

/// Whether `text`, in any letter case, is wholly one quant.
pub(crate) fn is_quant(text: &str) -> bool {
    quant_at(text.as_bytes(), 0).is_some_and(|(end, _)| end == text.len())
}

/// Whether `text` looks like a quant (S-9.14), for forgiving names
/// (S-9.13): after removing a trailing `-<n>bpw` or `-<n>.<n>bpw`, it
/// holds `/` or `\`, or is wholly one quant.
pub(crate) fn looks_like_quant(text: &str) -> bool {
    let core = text
        .rfind('-')
        .filter(|at| bpw(text.as_bytes(), *at) == Some(text.len()))
        .map_or(text, |at| &text[..at]);
    core.contains(['/', '\\']) || (!core.is_empty() && is_quant(core))
}

/// A file name without its extension and without a `-NNNNN-of-NNNNN`
/// part at its end.
fn stem(name: &str) -> &str {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let bytes = stem.as_bytes();
    let split = bytes.len() >= 15
        && bytes[bytes.len() - 15] == b'-'
        && &bytes[bytes.len() - 9..bytes.len() - 5] == b"-of-"
        && bytes[bytes.len() - 14..bytes.len() - 9]
            .iter()
            .chain(&bytes[bytes.len() - 5..])
            .all(u8::is_ascii_digit);
    if split {
        &stem[..stem.len() - 15]
    } else {
        stem
    }
}

/// A file's label (S-9.14), from its path in the repo (with `/`): the first
/// quant in its name (without the extension and a `-NNNNN-of-NNNNN` part),
/// preferring one that is not a float; else the same in its folders'
/// names, nearest first; else the last `-`-separated part of its name.
pub(crate) fn file_label(path: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = stem(parts.pop().unwrap_or_default());
    first_quant(name)
        .or_else(|| parts.iter().rev().find_map(|folder| first_quant(folder)))
        .unwrap_or_else(|| name.rsplit('-').next().unwrap_or(name).to_owned())
}

/// Whether `label` may name a version (S-17.16): not empty, no space at
/// either end, at most 512 characters, no control character, and no empty,
/// `.` or `..` part between `/` or `\`.
pub(crate) fn valid_version(label: &str) -> bool {
    !label.is_empty()
        && label.trim() == label
        && label.chars().count() <= 512
        && !label.chars().any(char::is_control)
        && label
            .split(['/', '\\'])
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The preferred member among `labels` (S-9.14): the first whose label
/// comes earliest in the ranking (letter case ignored); when that is a
/// float, the first whose label holds another quant, if any; when no label
/// is ranked, the first. `None` only when there are none.
pub(crate) fn preferred<S: AsRef<str>>(labels: &[S]) -> Option<usize> {
    let rank = |label: &str| {
        RANKING
            .iter()
            .position(|ranked| ranked.eq_ignore_ascii_case(label))
    };
    let best = labels
        .iter()
        .enumerate()
        .filter_map(|(at, label)| rank(label.as_ref()).map(|rank| (rank, at)))
        .min()
        .map(|(_, at)| at);
    let Some(best) = best else {
        return (!labels.is_empty()).then_some(0);
    };
    let float = FLOATS
        .iter()
        .any(|float| float.eq_ignore_ascii_case(labels[best].as_ref()));
    if !float {
        return Some(best);
    }
    let holds_another = labels
        .iter()
        .position(|label| quants(label.as_ref()).iter().any(|quant| !quant.float));
    Some(holds_another.unwrap_or(best))
}

#[cfg(test)]
#[path = "label-tests.rs"]
mod tests;
