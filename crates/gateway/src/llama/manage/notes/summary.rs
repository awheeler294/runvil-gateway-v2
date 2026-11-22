//! A release's change as plain text (S-13.29) and its links (S-13.30).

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

/// The first line of `notes` holding text, as written.
pub(crate) fn first_line(notes: &str) -> Option<&str> {
    notes.lines().find(|line| !line.trim().is_empty())
}

/// `line` as plain text (S-13.29): Markdown links replaced by their
/// label, backticks and `**` removed, runs of white space made one space.
pub(crate) fn summary(line: &str) -> String {
    let mut text = String::new();
    for piece in pieces(line) {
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
    let mut found = Vec::new();
    for piece in pieces(line) {
        match piece {
            Piece::Link { label, url } if is_github(url) => found.push(Link {
                label: plain(label),
                url: url.to_owned(),
            }),
            Piece::Link { .. } => {}
            Piece::Text(part) => {
                for word in part.split_whitespace() {
                    let url = word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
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

/// Whether `url` is under `https://github.com/` (S-13.30), with no white
/// space or control characters in it.
pub(crate) fn is_github(url: &str) -> bool {
    url.len() > GITHUB.len()
        && url.starts_with(GITHUB)
        && !url
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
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
