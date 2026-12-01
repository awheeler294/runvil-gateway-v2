//! Screens and parts undo what they start through core/cleanup.ts (sprint
//! 23): no `addEventListener` on `window`, `document` or `globalThis`, no
//! `setInterval`/`setTimeout` call and no `.watch(` (except `cleanup.watch(`)
//! in `web/src/screens` or `web/src/parts`, outside the kept lines below.
//! Listeners on elements a screen makes itself are fine: they go with them.

use crate::ts::{TsToken, ts_tokens};
use crate::web::TsFile;
use std::path::Path;

/// Kept lines, as (file, the line's text, why). Each is matched by the line's
/// trimmed text, so it follows the line if the file moves it.
type Kept = (&'static str, &'static str, &'static str);

const KEPT: &[Kept] = &[
    (
        "web/src/screens/api/try-controller.ts",
        "copyTimer = setTimeout(() => {",
        "re-armed by every Copy; the screen's stop clears it",
    ),
    (
        "web/src/screens/api/try-send.ts",
        "timer = setTimeout(() => {",
        "one request's limit, cleared when it ends; the returned stop is the request's own",
    ),
    (
        "web/src/screens/discover/draw.ts",
        "const timer = setTimeout(run, ms);",
        "the controller re-arms it and keeps each stop",
    ),
    (
        "web/src/screens/logs/draw.ts",
        "setTimeout(() => URL.revokeObjectURL(address), 10_000);",
        "fires after the screen is gone, on purpose: the download needs the address",
    ),
    (
        "web/src/screens/logs/draw.ts",
        "models: (watcher) => library.watch((now) => watcher(now.known ? now.rows.map(({ name, state, error }) => ({ name, state, error })) : null)),",
        "hands the stop to the requests tab, which keeps it",
    ),
    (
        "web/src/screens/model-folders/draw.ts",
        "watch: (watcher) => changes.watch((now) => watcher(stagedScanDirs(now))),",
        "hands the stop to the controller, which keeps it in its cleanup",
    ),
    (
        "web/src/parts/downloads/draw.ts",
        "downloads.watch((now) => {",
        "the bar lives as long as the page",
    ),
];

/// What a bare use is called in the problem line.
fn problem(token: &str) -> String {
    format!(
        "`{token}` outside core/cleanup.ts: collect it with makeCleanup() so it is undone with the screen"
    )
}

/// The lines of `text`, 1-based, trimmed.
fn line_text(text: &str, line: usize) -> &str {
    text.lines()
        .nth(line.saturating_sub(1))
        .unwrap_or("")
        .trim()
}

/// Whether the tokens before `at` (a `.` sits at `at`) end in a receiver that
/// is the page itself: `window`, `self`, `globalThis`, `document`, `document.body`.
fn page_receiver(tokens: &[TsToken], dot: usize, with_document: bool) -> bool {
    let word = |i: Option<usize>| i.and_then(|i| tokens.get(i));
    let before = word(dot.checked_sub(1));
    let global = |t: Option<&TsToken>| {
        t.is_some_and(|t| t.is_word("window") || t.is_word("self") || t.is_word("globalThis"))
    };
    if global(before) {
        return true;
    }
    if !with_document {
        return false;
    }
    before.is_some_and(|t| t.is_word("document"))
        || (before.is_some_and(|t| t.is_word("body"))
            && word(dot.checked_sub(2)).is_some_and(|t| t.is_punct('.'))
            && word(dot.checked_sub(3)).is_some_and(|t| t.is_word("document")))
}

/// The bare uses in `tokens`, as (line, name).
fn bare_uses(tokens: &[TsToken]) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let next_is_call = tokens.get(at + 1).is_some_and(|t| t.is_punct('('));
        let dot = at
            .checked_sub(1)
            .filter(|i| tokens.get(*i).is_some_and(|t| t.is_punct('.')));
        let name = if token.is_word("setInterval") {
            "setInterval"
        } else if token.is_word("setTimeout") {
            "setTimeout"
        } else if token.is_word("watch") {
            ".watch("
        } else if token.is_word("addEventListener") {
            "addEventListener on the window or document"
        } else {
            continue;
        };
        if !next_is_call {
            continue;
        }
        let bare = match (name, dot) {
            ("setInterval" | "setTimeout", None) => true,
            ("setInterval" | "setTimeout", Some(dot)) => page_receiver(tokens, dot, false),
            (".watch(", Some(dot)) => !dot
                .checked_sub(1)
                .and_then(|i| tokens.get(i))
                .is_some_and(|t| t.is_word("cleanup")),
            (_, Some(dot)) => page_receiver(tokens, dot, true),
            (_, None) => false,
        };
        if bare {
            found.push((token.line(), name));
        }
    }
    found
}

/// Every bare use in a screen or part (not a test) that is not a kept line.
pub(crate) fn bare_clean_up(root: &Path, files: &[TsFile]) -> Vec<String> {
    bare_clean_up_with(root, files, KEPT)
}

/// [`bare_clean_up`] with its own list of kept lines.
fn bare_clean_up_with(root: &Path, files: &[TsFile], kept_lines: &[Kept]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut used = vec![false; kept_lines.len()];
    for file in files {
        let place = file
            .path
            .strip_prefix(root)
            .unwrap_or(&file.path)
            .to_string_lossy()
            .replace('\\', "/");
        let in_scope = (place.starts_with("web/src/screens/")
            || place.starts_with("web/src/parts/"))
            && !place.ends_with(".test.ts");
        if !in_scope {
            continue;
        }
        for (line, name) in bare_uses(&ts_tokens(&file.text)) {
            let text = line_text(&file.text, line);
            let free = kept_lines
                .iter()
                .enumerate()
                .position(|(i, (path, kept, _))| !used[i] && *path == place && *kept == text);
            if let Some(at) = free {
                used[at] = true;
                continue;
            }
            problems.push(format!("{place}:{line}: {}", problem(name)));
        }
    }
    for (i, (path, kept, _)) in kept_lines.iter().enumerate() {
        if !used[i] {
            problems.push(format!("{path}: kept line no longer found: {kept}"));
        }
    }
    problems
}

#[cfg(test)]
#[path = "web_cleanup-tests.rs"]
mod tests;
