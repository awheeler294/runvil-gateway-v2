//! The page keeps shared state in services (sprint 23): no module-level
//! `let` or `var` outside `services/` and test files, except the kept ones.
//! Declarations are found in the TypeScript tokens, at module level: outside
//! every function, class, object and parenthesis, but inside a bare or
//! `if`/`for`/`while`/`try` block, which still declares module-level names.

use crate::ts::{TsToken, ts_tokens};
use crate::web::TsFile;
use std::collections::BTreeSet;
use std::path::Path;

/// Why every kept variable stays outside a service.
const REASON: &str = "core's own state: core cannot import services, and the one owner changes it only through its own exported functions";

/// Module-level variables kept outside services, as (file, name). Each may
/// be declared once.
const KEPT: &[(&str, &str)] = &[
    ("web/src/core/api.ts", "state"),
    ("web/src/core/api.ts", "mode"),
    ("web/src/core/api.ts", "transport"),
    ("web/src/core/api.ts", "announcer"),
    ("web/src/core/notices.ts", "shown"),
];

/// Words before `(` whose `{ … }` body is a block, not a function.
const BLOCK_HEADS: &[&str] = &["if", "for", "while", "switch", "catch", "with"];

/// Words straight before `{` that make it a block.
const BLOCK_WORDS: &[&str] = &["else", "try", "finally", "do", "catch"];

/// Words that continue an expression when they start the next line.
const CONTINUING: &[&str] = &["in", "instanceof", "as", "satisfies", "of"];

/// Every unlisted module-level `let`/`var` in a page file that is not a
/// service or a test.
pub(crate) fn loose_state(root: &Path, files: &[TsFile]) -> Vec<String> {
    let mut problems = Vec::new();
    for file in files {
        let place = file
            .path
            .strip_prefix(root)
            .unwrap_or(&file.path)
            .to_string_lossy()
            .replace('\\', "/");
        let in_page = place.starts_with("web/src/")
            && !place.starts_with("web/src/services/")
            && !place.ends_with(".test.ts");
        if !in_page {
            continue;
        }
        let mut used = BTreeSet::new();
        for (name, line) in declared(&ts_tokens(&file.text)) {
            let listed = KEPT
                .iter()
                .any(|(path, kept)| *path == place && *kept == name);
            if listed && used.insert(name.clone()) {
                continue;
            }
            let why = if listed {
                format!("is declared again (kept once: {REASON})")
            } else {
                "belongs in a service (web/src/services)".to_string()
            };
            problems.push(format!("{place}:{line}: module-level `{name}` {why}"));
        }
    }
    problems
}

/// The names declared by module-level `let` and `var`, with their lines.
fn declared(tokens: &[TsToken]) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    let mut scopes: Vec<bool> = Vec::new();
    let mut parens = 0usize;
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        match token {
            TsToken::Punct('(', _) => parens += 1,
            TsToken::Punct(')', _) => parens = parens.saturating_sub(1),
            TsToken::Punct('{', _) => scopes.push(parens == 0 && is_block(tokens, i)),
            TsToken::Punct('}', _) => {
                scopes.pop();
            }
            TsToken::Word(word, _)
                if (word == "let" || word == "var")
                    && parens == 0
                    && scopes.iter().all(|block| *block)
                    && !i
                        .checked_sub(1)
                        .and_then(|p| tokens.get(p))
                        .is_some_and(|t| t.is_punct('.')) =>
            {
                i = declarators(tokens, i + 1, &mut found);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    found
}

/// Whether the `{` at `at` opens a block (so its `let`s are module-level).
fn is_block(tokens: &[TsToken], at: usize) -> bool {
    let Some(prev) = at.checked_sub(1).and_then(|p| tokens.get(p)) else {
        return true;
    };
    match prev {
        TsToken::Punct(';' | '{', _) => true,
        TsToken::Word(word, _) => BLOCK_WORDS.contains(&word.as_str()),
        TsToken::Punct(')', _) => {
            let mut depth = 0usize;
            for open in (0..at).rev() {
                match tokens.get(open) {
                    Some(t) if t.is_punct(')') => depth += 1,
                    Some(t) if t.is_punct('(') => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            return head_is_block(tokens, open);
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        _ => false,
    }
}

/// Whether the word before the `(` at `open` is `if`, `for` and so on.
fn head_is_block(tokens: &[TsToken], open: usize) -> bool {
    let word = |at: Option<usize>| match at.and_then(|p| tokens.get(p)) {
        Some(TsToken::Word(word, _)) => Some(word.as_str()),
        _ => None,
    };
    match word(open.checked_sub(1)) {
        Some("await") => word(open.checked_sub(2)) == Some("for"),
        Some(head) => BLOCK_HEADS.contains(&head),
        None => false,
    }
}

/// Reads the declarators after a `let`/`var` (the first at `start`), adding
/// their names; gives the index after the statement's declarators.
fn declarators(tokens: &[TsToken], start: usize, found: &mut Vec<(String, usize)>) -> usize {
    let mut i = start;
    loop {
        match tokens.get(i) {
            Some(TsToken::Word(name, line)) => {
                found.push((name.clone(), *line));
                i += 1;
            }
            Some(TsToken::Punct('{' | '[', _)) => i = pattern_names(tokens, i, found),
            _ => return i,
        }
        i = skip_rest(tokens, i);
        if tokens.get(i).is_some_and(|t| t.is_punct(',')) {
            i += 1;
        } else {
            return i;
        }
    }
}

/// Reads a destructuring pattern opening at `open`, adding its names;
/// gives the index after it.
fn pattern_names(tokens: &[TsToken], open: usize, found: &mut Vec<(String, usize)>) -> usize {
    let mut nest = 0usize;
    let mut j = open;
    while let Some(token) = tokens.get(j) {
        match token {
            TsToken::Punct('{' | '[' | '(', _) => nest += 1,
            TsToken::Punct('}' | ']' | ')', _) => {
                nest = nest.saturating_sub(1);
                if nest == 0 {
                    return j + 1;
                }
            }
            TsToken::Punct('=', _) => {
                // A default value: skip to the next `,` or the end of this level.
                let mut depth = 0usize;
                while let Some(next) = tokens.get(j + 1) {
                    match next {
                        TsToken::Punct('(' | '[' | '{', _) => depth += 1,
                        TsToken::Punct(')' | ']' | '}', _) => {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        }
                        TsToken::Punct(',', _) if depth == 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
            }
            TsToken::Word(name, line) => {
                let is_key = tokens.get(j + 1).is_some_and(|t| t.is_punct(':'));
                if !is_key {
                    found.push((name.clone(), *line));
                }
            }
            _ => {}
        }
        j += 1;
    }
    j
}

/// Skips a declarator's type and initializer; gives the index of the `,`
/// or `;` that ends it, of the closing brace around it, or of the next
/// statement when the line ends without a `;`.
fn skip_rest(tokens: &[TsToken], from: usize) -> usize {
    let (mut nest, mut angle, mut seen_eq) = (0usize, 0usize, false);
    let mut j = from;
    while let Some(token) = tokens.get(j) {
        match token {
            TsToken::Punct('(' | '[' | '{', _) => nest += 1,
            TsToken::Punct(')' | ']' | '}', _) => {
                if nest == 0 {
                    return j;
                }
                nest -= 1;
            }
            TsToken::Punct('<', _) if !seen_eq && nest == 0 => angle += 1,
            TsToken::Punct('>', _) if !seen_eq && angle > 0 => angle -= 1,
            TsToken::Punct('=', _) => {
                if tokens.get(j + 1).is_some_and(|t| t.is_punct('>')) {
                    j += 1;
                } else if nest == 0 && angle == 0 {
                    seen_eq = true;
                }
            }
            TsToken::Punct(',', _) if nest == 0 && angle == 0 => return j,
            TsToken::Punct(';', _) if nest == 0 => return j,
            TsToken::Word(word, line) if nest == 0 && angle == 0 && j > from => {
                let ends_line = tokens.get(j - 1).is_some_and(|prev| {
                    prev.line() < *line
                        && matches!(
                            prev,
                            TsToken::Word(..)
                                | TsToken::Str(..)
                                | TsToken::Template(_)
                                | TsToken::Punct(')' | ']' | '}', _)
                        )
                });
                if ends_line && !CONTINUING.contains(&word.as_str()) {
                    return j;
                }
            }
            _ => {}
        }
        j += 1;
    }
    j
}
