//! A release's change as plain text (S-13.29) and its links (S-13.30).
//!
//! Invisible format characters (right-to-left overrides, zero-width
//! characters and the like, [`invisible`]) are removed from the line before
//! it is read, and a bare address leaves out the marks around it
//! (OVERNIGHT-DECISIONS.md 198; settled with the route).

use schemars::JsonSchema;
use serde::Serialize;

/// One link in a change (S-13.30): only to `https://github.com/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "LlamaReleaseNoteLink")]
pub(crate) struct Link {
    /// What it is called.
    pub(crate) label: String,
    /// Where it goes, under `https://github.com/`.
    pub(crate) url: String,
}

/// Where links may go (S-13.30).
const GITHUB: &str = "https://github.com/";

/// A piece of a line: text, or a Markdown link `[label](url)`.
enum Piece<'a> {
    Text(&'a str),
    Link { label: &'a str, url: &'a str },
}

/// The first line of `notes` holding text, as written: a line of only
/// white space and invisible characters does not count.
pub(crate) fn first_line(notes: &str) -> Option<&str> {
    notes.lines().find(|line| {
        line.chars()
            .any(|character| !character.is_whitespace() && !invisible(character))
    })
}

/// Whether `character` is an invisible character: Unicode's "format"
/// category (soft hyphens, zero-width spaces and joiners, direction marks,
/// embeddings, overrides and isolates, word joiners, the byte order mark,
/// tags and the like), and the blanks and joiners that show nothing (the
/// Hangul fillers, the braille blank, the combining grapheme joiner and the
/// variation selectors; 9f review).
pub(crate) fn invisible(character: char) -> bool {
    matches!(
        u32::from(character),
        0x00AD
            | 0x034F
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x115F..=0x1160
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0x2800
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

/// `line` without its invisible format characters.
fn visible(line: &str) -> String {
    line.chars()
        .filter(|character| !invisible(*character))
        .collect()
}

/// Marks that may open around a bare address.
const OPENING: &[char] = &[
    '*', '"', '\'', '<', '(', '[', '{', '`', '\u{201C}', '\u{2018}', '\u{AB}',
];

/// Marks that end an address wherever they are: quotes, apostrophes,
/// backticks and angle brackets.
const ENDING: &[char] = &[
    '"', '\'', '<', '>', '`', '\u{201C}', '\u{201D}', '\u{2018}', '\u{2019}', '\u{AB}', '\u{BB}',
];

/// Marks and punctuation that may close after a bare address.
const CLOSING: &[char] = &[
    '*', '"', '\'', '>', ')', ']', '}', '`', '.', ',', ';', ':', '!', '?', '\u{201D}', '\u{2019}',
    '\u{BB}',
];

/// `word` as an address: without the marks opening and closing around it,
/// and ending at the first mark no address holds. Used for bare addresses
/// and, after any title, for Markdown link addresses (9f review).
fn bare(word: &str) -> &str {
    let word = word.trim_start_matches(OPENING);
    let word = word.find(ENDING).map_or(word, |end| &word[..end]);
    word.trim_end_matches(CLOSING)
}

/// `line` as plain text (S-13.29): Markdown links replaced by their
/// label, backticks and `**` removed, runs of white space made one space.
pub(crate) fn summary(line: &str) -> String {
    let line = visible(line);
    let mut text = String::new();
    for piece in pieces(&line) {
        match piece {
            Piece::Text(part) => text.push_str(part),
            Piece::Link { label, .. } => text.push_str(label),
        }
    }
    plain(&text)
}

/// The `https://github.com/` links written in `line` (S-13.30): Markdown
/// links with their label, and bare addresses labelled with themselves.
/// Any other link is left out (it stays plain text in the summary).
pub(crate) fn links(line: &str) -> Vec<Link> {
    let line = visible(line);
    let mut found = Vec::new();
    for piece in pieces(&line) {
        match piece {
            Piece::Link { label, url } if is_github(link_address(url)) => found.push(Link {
                label: plain(label),
                url: link_address(url).to_owned(),
            }),
            Piece::Link { .. } => {}
            Piece::Text(part) => {
                for word in part.split_whitespace() {
                    let url = bare(word);
                    if is_github(url) {
                        found.push(Link {
                            label: url.to_owned(),
                            url: url.to_owned(),
                        });
                    }
                }
            }
        }
    }
    found
}

/// A Markdown link's address `url`: its first word (a title may follow),
/// cleaned as a bare address is.
fn link_address(url: &str) -> &str {
    bare(url.split_whitespace().next().unwrap_or_default())
}

/// Whether `url` is under `https://github.com/` (S-13.30), with no white
/// space, control or invisible characters and no backslash in it.
pub(crate) fn is_github(url: &str) -> bool {
    url.len() > GITHUB.len()
        && url.starts_with(GITHUB)
        && !url.chars().any(|character| {
            character.is_whitespace()
                || character.is_control()
                || invisible(character)
                || character == '\\'
        })
}

/// `text` with backticks and `**` removed and white space made single
/// spaces, trimmed. Backticks go first, so that removing them cannot join
/// two `*` into a `**` that stays.
fn plain(text: &str) -> String {
    text.replace('`', "")
        .replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `line` split into text and Markdown links.
fn pieces(line: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut rest = line;
    // One pass: a label holds no `]`, so it ends at the first `]` after
    // its `[`, and every `[` before that `]` shares its fate.
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']').map(|at| open + at) else {
            break;
        };
        let after_label = &rest[close + 1..];
        let Some(from_url) = after_label.strip_prefix('(') else {
            found.push(Piece::Text(&rest[..=close]));
            rest = after_label;
            continue;
        };
        // No `)` left: no link can finish anywhere after this.
        let Some((url, after)) = from_url.split_once(')') else {
            break;
        };
        found.push(Piece::Text(&rest[..open]));
        found.push(Piece::Link {
            label: &rest[open + 1..close],
            url: url.trim(),
        });
        rest = after;
    }
    found.push(Piece::Text(rest));
    found
}

#[cfg(test)]
#[path = "summary-tests.rs"]
mod tests;
