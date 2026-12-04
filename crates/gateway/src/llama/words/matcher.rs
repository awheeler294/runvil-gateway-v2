//! Finding a list of control words in text and disarming them (S-5.23's
//! matching rules, S-5.24): each word matches only itself, except that a
//! `<NAME=example>` word matches any name, an `<a b="x">` word any value, a
//! full-width DeepSeek word any separator, and (fallback list only) a
//! `<|...|>` word either closing. Of several words that match at one place
//! the longest wins.

use std::collections::HashMap;

/// The longest run of "any" characters (a name or a value) a word may
/// match, so a hostile text costs a bounded scan at each place.
const ANY_LIMIT: usize = 200;

/// The separators a full-width word's name may carry, for each of its
/// separators (`▁`, `_` or a space).
const SEPARATORS: [&str; 4] = ["▁", "_", "\\_", " "];

/// One part of a word.
#[derive(Debug, Clone)]
enum Piece {
    /// This text.
    Text(String),
    /// The longest of these texts that is there.
    OneOf(Vec<String>),
    /// One or more characters that are none of these.
    Any(&'static [char]),
    /// One or more spaces.
    Spaces,
}

/// A word as its parts.
type Pattern = Vec<Piece>;

/// A list of words, ready to be found in text.
#[derive(Debug, Clone, Default)]
pub(crate) struct Matcher {
    /// The words, by the first two characters of their first text.
    index: HashMap<(char, char), Vec<Pattern>>,
}

impl Matcher {
    /// The matcher of `words`; with `either_closing`, a `<|...|>` word also
    /// matches with `>` for its closing `|>` (S-5.26).
    pub(crate) fn of(words: &[&str], either_closing: bool) -> Self {
        let mut matcher = Self::default();
        for word in words {
            let pattern = pattern(word, either_closing);
            let Some(Piece::Text(first)) = pattern.first() else {
                continue;
            };
            let mut chars = first.chars();
            if let (Some(a), Some(b)) = (chars.next(), chars.next()) {
                matcher.index.entry((a, b)).or_default().push(pattern);
            }
        }
        matcher
    }

    /// The length in bytes of the longest word at the start of `text`.
    fn longest(&self, text: &str) -> Option<usize> {
        let mut chars = text.chars();
        let key = (chars.next()?, chars.next()?);
        self.index
            .get(&key)?
            .iter()
            .filter_map(|pattern| length(pattern, text))
            .max()
    }

    /// Whether a word is anywhere in `text`.
    pub(crate) fn finds(&self, text: &str) -> bool {
        text.char_indices()
            .any(|(at, _)| self.longest(&text[at..]).is_some())
    }

    /// `text` with one plain space after the first character of each word
    /// found in it (S-5.24).
    pub(crate) fn disarm(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let (mut at, mut copied) = (0, 0);
        while at < text.len() {
            let rest = &text[at..];
            let first = rest.chars().next().map_or(1, char::len_utf8);
            match self.longest(rest) {
                Some(found) => {
                    out.push_str(&text[copied..at]);
                    out.push_str(&rest[..first]);
                    out.push(' ');
                    out.push_str(&rest[first..found]);
                    at += found;
                    copied = at;
                }
                None => at += first,
            }
        }
        out.push_str(&text[copied..]);
        out
    }
}

/// The length in bytes `pattern` matches at the start of `text`.
fn length(pattern: &[Piece], text: &str) -> Option<usize> {
    let mut at = 0;
    for piece in pattern {
        let rest = &text[at..];
        at += match piece {
            Piece::Text(text) => rest.starts_with(text.as_str()).then_some(text.len())?,
            Piece::OneOf(texts) => texts
                .iter()
                .filter(|text| rest.starts_with(text.as_str()))
                .map(String::len)
                .max()?,
            Piece::Any(stops) => {
                let run: usize = rest
                    .chars()
                    .take(ANY_LIMIT)
                    .take_while(|c| !stops.contains(c))
                    .map(char::len_utf8)
                    .sum();
                (run > 0).then_some(run)?
            }
            Piece::Spaces => {
                let run = rest.bytes().take_while(|byte| *byte == b' ').count();
                (run > 0).then_some(run)?
            }
        };
    }
    Some(at)
}

/// `word` as parts.
fn pattern(word: &str, either_closing: bool) -> Pattern {
    full_width(word)
        .or_else(|| named(word))
        .or_else(|| attributes(word))
        .or_else(|| {
            if either_closing
                && let Some(open) = word.strip_suffix("|>")
                && word.starts_with("<|")
            {
                return Some(vec![
                    Piece::Text(open.to_owned()),
                    Piece::OneOf(vec!["|>".to_owned(), ">".to_owned()]),
                ]);
            }
            None
        })
        .unwrap_or_else(|| vec![Piece::Text(word.to_owned())])
}

/// A full-width word (`<｜name｜>`) whose name has separators.
fn full_width(word: &str) -> Option<Pattern> {
    let name = word.strip_prefix("<｜")?.strip_suffix("｜>")?;
    if !name.contains(['▁', '_', ' ']) {
        return None;
    }
    let mut pattern = Vec::new();
    let mut text = "<｜".to_owned();
    for c in name.chars() {
        if matches!(c, '▁' | '_' | ' ') {
            pattern.push(Piece::Text(std::mem::take(&mut text)));
            pattern.push(Piece::OneOf(SEPARATORS.map(str::to_owned).to_vec()));
        } else {
            text.push(c);
        }
    }
    text.push_str("｜>");
    pattern.push(Piece::Text(text));
    Some(pattern)
}

/// A `<NAME=example>` word: `<NAME=`, any name, `>`.
fn named(word: &str) -> Option<Pattern> {
    let inner = word.strip_prefix('<')?.strip_suffix('>')?;
    let (name, value) = inner.split_once('=')?;
    let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    (plain && !value.is_empty() && !value.contains([' ', '<', '>'])).then(|| {
        vec![
            Piece::Text(format!("<{name}=")),
            Piece::Any(&[' ', '<', '>']),
            Piece::Text(">".to_owned()),
        ]
    })
}

/// An `<a b="x">` word: `<a`, spaces, `b="`, any value, `"`, and so on.
fn attributes(word: &str) -> Option<Pattern> {
    let inner = word.strip_prefix('<')?.strip_suffix('>')?;
    let (name, mut rest) = inner.split_once(' ')?;
    let word_char = |c: char| !c.is_whitespace() && !"=\"<>".contains(c);
    if name.is_empty() || !name.chars().all(word_char) {
        return None;
    }
    let mut pattern = vec![Piece::Text(format!("<{name}"))];
    loop {
        rest = rest.trim_start_matches(' ');
        let (attribute, after) = rest.split_once("=\"")?;
        let (value, after) = after.split_once('"')?;
        if attribute.is_empty() || !attribute.chars().all(word_char) || value.contains(['<', '>']) {
            return None;
        }
        pattern.push(Piece::Spaces);
        pattern.push(Piece::Text(format!("{attribute}=\"")));
        pattern.push(Piece::Any(&['"', '<', '>']));
        pattern.push(Piece::Text("\"".to_owned()));
        if after.is_empty() {
            break;
        }
        if !after.starts_with(' ') {
            return None;
        }
        rest = after;
    }
    pattern.push(Piece::Text(">".to_owned()));
    Some(pattern)
}

#[cfg(test)]
#[path = "matcher-tests.rs"]
mod tests;
