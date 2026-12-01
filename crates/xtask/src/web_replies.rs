//! The page reads the Gateway's answers through the types made from
//! `docs/openapi.json` (sprint 23, 23.6), not through shapes written by
//! hand. In page files of `services/`, `screens/` and `parts/` (not tests) it
//! refuses:
//!
//! - a cast to a written-out object shape (`value as { name: string }`,
//!   `as Readonly<{ … }>`, `as Array<{ … }>`);
//! - a local `interface`, or a `type` of any shape (`{ … }`, `Readonly<{ … }>`,
//!   a union of objects), with a snake_case field, bare or quoted
//!   (`size_bytes: number`, `"size_bytes": number`): the page's own types use camelCase, so a
//!   snake_case field is a copy of a Gateway reply's field;
//! - `loose<T>` or `Loose<T>` of a type with an index signature or of a
//!   `Record`, which says nothing about its fields.
//!
//! The casts to `Record<string, unknown>` that follow an object check are
//! not looked at. Found in the TypeScript tokens, so comments and strings
//! never count.

use crate::ts::{TsToken, ts_tokens};
use crate::web::TsFile;
use std::collections::BTreeSet;
use std::path::Path;

/// Every hand-written reply shape in the page's services, screens and parts.
pub(crate) fn reply_shapes(root: &Path, files: &[TsFile]) -> Vec<String> {
    let parsed: Vec<(String, Vec<TsToken>)> = files
        .iter()
        .map(|file| {
            let place = file
                .path
                .strip_prefix(root)
                .unwrap_or(&file.path)
                .to_string_lossy()
                .replace('\\', "/");
            (place, ts_tokens(&file.text))
        })
        .collect();
    let open: BTreeSet<String> = parsed
        .iter()
        .flat_map(|(_, tokens)| open_types(tokens))
        .collect();
    let mut problems = Vec::new();
    for (place, tokens) in &parsed {
        let watched = ["web/src/services/", "web/src/screens/", "web/src/parts/"]
            .iter()
            .any(|folder| place.starts_with(folder))
            && !place.ends_with(".test.ts");
        if !watched {
            continue;
        }
        for (line, what) in found_in(tokens, &open) {
            problems.push(format!("{place}:{line}: {what}"));
        }
    }
    problems
}

/// The index of the token closing the bracket opened at `open`.
fn closing(tokens: &[TsToken], open: usize, left: char, right: char) -> usize {
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        if token.is_punct(left) {
            depth += 1;
        } else if token.is_punct(right) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return at;
            }
        }
    }
    tokens.len()
}

/// Whether `tokens` hold an index signature (`[key: string]:`).
fn has_index_signature(tokens: &[TsToken]) -> bool {
    tokens.windows(5).any(|w| {
        w[0].is_punct('[')
            && matches!(w[1], TsToken::Word(..))
            && w[2].is_punct(':')
            && matches!(w[3], TsToken::Word(..))
            && w[4].is_punct(']')
    })
}

/// A declaration at `at` (`interface` or `type`): its name and the span of
/// its body tokens. An interface's is its `{ … }`; an alias's is everything
/// after `=` up to the `;` that ends it.
fn declaration(tokens: &[TsToken], at: usize) -> Option<(String, std::ops::Range<usize>)> {
    let TsToken::Word(name, _) = tokens.get(at + 1)? else {
        return None;
    };
    if tokens[at].is_word("interface") {
        let start = (at + 2..tokens.len().min(at + 40)).find(|&i| tokens[i].is_punct('{'))?;
        let end = closing(tokens, start, '{', '}').min(tokens.len());
        return Some((name.clone(), start..end));
    }
    let mut next = at + 2;
    if tokens.get(next)?.is_punct('<') {
        next = closing(tokens, next, '<', '>') + 1;
    }
    if !tokens.get(next)?.is_punct('=') {
        return None;
    }
    let start = next + 1;
    let mut depth = 0usize;
    let mut end = tokens.len();
    for (i, token) in tokens.iter().enumerate().skip(start) {
        if ['{', '(', '['].iter().any(|&c| token.is_punct(c)) {
            depth += 1;
        } else if ['}', ')', ']'].iter().any(|&c| token.is_punct(c)) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && token.is_punct(';') {
            end = i;
            break;
        }
    }
    Some((name.clone(), start..end))
}

/// The names of the types declared with an index signature or as a `Record`.
fn open_types(tokens: &[TsToken]) -> Vec<String> {
    let mut names = Vec::new();
    for at in 0..tokens.len() {
        if !(tokens[at].is_word("interface") || tokens[at].is_word("type")) {
            continue;
        }
        if let Some((name, body)) = declaration(tokens, at) {
            let record = tokens[at].is_word("type")
                && tokens.get(body.start).is_some_and(|t| t.is_word("Record"));
            if record || has_index_signature(&tokens[body]) {
                names.push(name);
            }
        }
    }
    names
}

/// A property name read from the replies' snake_case.
fn snake_case(word: &str) -> bool {
    word.contains('_')
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && word.chars().next().is_some_and(|c| c.is_ascii_lowercase())
}

/// Every problem of one file, with its line.
fn found_in(tokens: &[TsToken], open: &BTreeSet<String>) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for at in 0..tokens.len() {
        let line = tokens[at].line();
        if tokens[at].is_word("as") && cast_to_shape(tokens, at + 1) {
            found.push((
                line,
                "a cast to a written-out shape: read the reply through its generated type"
                    .to_string(),
            ));
        }
        let declares = tokens[at].is_word("interface") || tokens[at].is_word("type");
        if declares
            && let Some((name, body)) = declaration(tokens, at)
            && let Some(field) = copied_field(&tokens[body])
        {
            found.push((line, format!("`{name}` has the snake_case field `{field}`: a copy of a Gateway shape; use the generated type")));
        }
        let is_loose = tokens[at].is_word("loose") || tokens[at].is_word("Loose");
        if is_loose && tokens.get(at + 1).is_some_and(|t| t.is_punct('<')) {
            let end = closing(tokens, at + 1, '<', '>').min(tokens.len());
            let argument = &tokens[at + 2..end];
            let free = argument
                .iter()
                .any(|t| matches!(t, TsToken::Word(w, _) if w == "Record" || open.contains(w)))
                || has_index_signature(argument);
            if free {
                found.push((
                    line,
                    "`loose` of a type with an index signature or a Record names no fields"
                        .to_string(),
                ));
            }
        }
    }
    found
}

/// Whether the type written at `at` is an object shape: `{ … }`, or a
/// wrapper over one (`Readonly<{ … }>`, `Array<{ … }>`).
fn cast_to_shape(tokens: &[TsToken], at: usize) -> bool {
    match tokens.get(at) {
        Some(token) if token.is_punct('{') => true,
        Some(TsToken::Word(..)) => {
            tokens.get(at + 1).is_some_and(|t| t.is_punct('<'))
                && tokens.get(at + 2).is_some_and(|t| t.is_punct('{'))
        }
        _ => false,
    }
}

/// The first snake_case property declared in a type body.
fn copied_field(body: &[TsToken]) -> Option<String> {
    body.windows(2).enumerate().find_map(|(i, w)| {
        let (TsToken::Word(name, _) | TsToken::Str(name, _)) = &w[0] else {
            return None;
        };
        let after = if w[1].is_punct('?') {
            body.get(i + 2)
        } else {
            Some(&w[1])
        };
        (snake_case(name) && after.is_some_and(|t| t.is_punct(':'))).then(|| name.clone())
    })
}

#[cfg(test)]
#[path = "web_replies-tests.rs"]
mod tests;
