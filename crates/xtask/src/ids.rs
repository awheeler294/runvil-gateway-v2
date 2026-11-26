//! Spec IDs: how the spec defines them, how tests name them, and the
//! "not yet built" list (R-35, R-36, PLAN.md "The ID check").
//!
//! The spec defines an ID with a level-3 heading that starts with it, outside
//! code blocks: `### S-2.17 The Hugging Face cache location`. Every other
//! mention (`(S-2.2)`, `Related. C-12.1`) is a cross-reference.

use std::fmt;

use crate::checks::closing;
use crate::lexer::{Token, tokens};

/// The three documents and the letter of the IDs each defines, in order.
pub(crate) const DOCUMENTS: [(&str, char); 3] = [
    ("SPEC.md", 'S'),
    ("COMPATIBILITY.md", 'C'),
    ("ENHANCEMENTS.md", 'E'),
];

/// A spec ID such as `S-2.17`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Id {
    letter: char,
    section: u32,
    item: u32,
}

impl Id {
    /// The document order of the ID's letter (S, C, E).
    fn rank(self) -> usize {
        DOCUMENTS
            .iter()
            .position(|(_, letter)| *letter == self.letter)
            .unwrap_or(DOCUMENTS.len())
    }

    /// Reads `S-2.17`; `None` when the text is not exactly one ID.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut chars = text.chars();
        let letter = chars.next().filter(|c| matches!(c, 'S' | 'C' | 'E'))?;
        let rest = chars.as_str().strip_prefix('-')?;
        let (section, item) = rest.split_once('.')?;
        Some(Self {
            letter,
            section: number(section)?,
            item: number(item)?,
        })
    }

    /// How a test name starts for this ID: `s2_17_`.
    pub(crate) fn test_prefix(self) -> String {
        format!(
            "{}{}_{}_",
            self.letter.to_ascii_lowercase(),
            self.section,
            self.item
        )
    }
}

impl Ord for Id {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.rank(), self.section, self.item).cmp(&(other.rank(), other.section, other.item))
    }
}

impl PartialOrd for Id {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}.{}", self.letter, self.section, self.item)
    }
}

/// Digits only, no leading zero (IDs are written `S-2.7`, never `S-2.07`).
fn number(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok()
}

/// The IDs a document defines.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DefinedIds {
    /// The IDs in force, in order.
    pub(crate) live: Vec<Id>,
    /// The IDs whose heading ends with `(removed)`, in order (R-36,
    /// DECISIONS.md D-132): kept, since IDs are never reused, but the ID
    /// check skips them.
    pub(crate) removed: Vec<Id>,
}

/// The heading ending that marks an ID removed (R-36).
const REMOVED: &str = "(removed)";

/// The IDs a document defines, in order. `letter` is the document's letter;
/// a definition with another letter, or one defined twice (removed or not),
/// is an error.
pub(crate) fn defined_ids(document: &str, letter: char, text: &str) -> Result<DefinedIds, String> {
    let mut found = DefinedIds::default();
    let mut in_code = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let Some(heading) = line.strip_prefix("### ").filter(|_| !in_code) else {
            continue;
        };
        let first = heading.split_whitespace().next().unwrap_or("");
        let Some(id) = Id::parse(first) else {
            continue;
        };
        let place = format!("{document} line {}", index + 1);
        if id.letter != letter {
            return Err(format!(
                "{place} defines {id}, but {document} defines {letter}- IDs"
            ));
        }
        if found.live.contains(&id) || found.removed.contains(&id) {
            return Err(format!("{place} defines {id} a second time"));
        }
        if heading.trim_end().ends_with(REMOVED) {
            found.removed.push(id);
        } else {
            found.live.push(id);
        }
    }
    Ok(found)
}

/// The IDs a test name starts with: `c3_3_c3_5_two_launches` names C-3.3
/// and C-3.5. Each number runs to the next `_`, so `c1_10_x` is C-1.10,
/// never C-1.1. A number with a leading zero (`c1_01_x`) is an error.
pub(crate) fn ids_in_name(name: &str) -> Result<Vec<Id>, String> {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let mut ids = Vec::new();
    let mut parts = name.split('_').peekable();
    while let Some(head) = parts.peek().copied() {
        let mut chars = head.chars();
        let letter = match chars.next() {
            Some('s') => 'S',
            Some('c') => 'C',
            Some('e') => 'E',
            _ => break,
        };
        let section_text = chars.as_str();
        let mut ahead = parts.clone();
        ahead.next();
        let item_text = ahead.next().unwrap_or("");
        if !digits(section_text) || !digits(item_text) {
            break;
        }
        let (Some(section), Some(item)) = (number(section_text), number(item_text)) else {
            return Err(format!(
                "{head}_{item_text} has a leading zero; write it {}{}_{}",
                letter.to_ascii_lowercase(),
                section_text.trim_start_matches('0'),
                item_text.trim_start_matches('0')
            ));
        };
        ids.push(Id {
            letter,
            section,
            item,
        });
        parts = ahead;
    }
    Ok(ids)
}

/// A test function: its name and line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestFn {
    /// The function's name.
    pub(crate) name: String,
    /// Its 1-based line.
    pub(crate) line: usize,
}

/// The test functions in Rust source: functions with an attribute whose path
/// ends in `test` (`#[test]`, `#[tokio::test]`).
pub(crate) fn test_functions(source: &str) -> Vec<TestFn> {
    let found = tokens(source);
    let mut tests = Vec::new();
    let mut marked = false;
    let mut at = 0;
    while at < found.len() {
        let token = &found[at];
        if token.is_punct('#') && found.get(at + 1).is_some_and(|t| t.is_punct('[')) {
            marked |= attribute_is_test(&found[at + 2..]);
            at = closing(&found, at + 1, '[', ']');
            continue;
        }
        if token.is_ident("fn") {
            if let Some(Token::Ident(name, line)) = found.get(at + 1)
                && marked
            {
                tests.push(TestFn {
                    name: name.clone(),
                    line: *line,
                });
            }
            marked = false;
        } else if token.is_punct(';') || token.is_punct('{') || token.is_punct('}') {
            marked = false;
        }
        at += 1;
    }
    tests
}

/// Whether an attribute's path (the tokens after `#[`) ends in `test`.
fn attribute_is_test(after_bracket: &[Token]) -> bool {
    let mut last = None;
    let mut at = 0;
    while let Some(Token::Ident(word, _)) = after_bracket.get(at) {
        last = Some(word.as_str());
        let colons = after_bracket.get(at + 1).is_some_and(|t| t.is_punct(':'))
            && after_bracket.get(at + 2).is_some_and(|t| t.is_punct(':'));
        if !colons {
            break;
        }
        at += 3;
    }
    last == Some("test")
}

#[cfg(test)]
#[path = "ids-tests.rs"]
mod tests;
