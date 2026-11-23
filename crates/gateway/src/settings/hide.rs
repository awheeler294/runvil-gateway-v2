//! Hiding the secrets written in the settings file from a TOML error
//! message (S-3.15), moved out of `settings.rs` for the 500-line limit.

/// Whether the key `piece` (as written, maybe quoted) names a table whose
/// values are keys: `headers` or `env` (OVERNIGHT-DECISIONS.md 397).
fn holds_keys(piece: &str) -> bool {
    crate::settings::view::config::holds_keys(piece.trim().trim_matches(['"', '\'']))
}

/// The pieces of the written `value` to hide: all of it, and each piece
/// between quotes, brackets, commas and spaces; in an inline table of keys
/// (`in_table`), only what follows each name's `=`.
fn pieces_of<'a>(value: &'a str, in_table: bool, pieces: &mut Vec<&'a str>) {
    pieces.push(value.trim());
    let inline = in_table && value.trim_start().starts_with('{');
    for item in value.split([',', '{', '}', '[', ']']) {
        let item = match item.split_once('=') {
            Some((_, after)) if inline => after,
            _ => item,
        };
        pieces.extend(
            item.split(|c: char| c.is_whitespace() || "\"'".contains(c))
                .filter(|piece| !piece.is_empty()),
        );
    }
}

/// `message` with every value written for an `api_key` or a `token` (the
/// Hugging Face token), or in a `headers` or `env` table, in `text`
/// replaced by `<redacted>`, so a TOML error that quotes a wrongly written
/// secret never shows it (S-3.15). Each piece of such a value (between
/// quotes, brackets, commas and spaces) is hidden, longest first; the
/// names in a `headers` or `env` table stay.
pub(super) fn hide_written_keys(message: &str, text: &str) -> String {
    let mut pieces: Vec<&str> = Vec::new();
    // Whether the lines are in a `[... .headers]` or `[... .env]` table.
    let mut in_keys = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            let name = trimmed.trim_start_matches('[');
            let name = name.split(']').next().unwrap_or(name);
            in_keys = name.split('.').any(holds_keys);
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let last = name.rsplit('.').next().unwrap_or(name);
        let in_table = name.split('.').any(holds_keys);
        let key = matches!(last.trim().trim_matches(['"', '\'']), "api_key" | "token");
        if key || in_table || in_keys {
            pieces_of(value, in_table, &mut pieces);
        }
    }
    pieces.sort_by_key(|piece| std::cmp::Reverse(piece.len()));
    let mut message = message.to_owned();
    for piece in pieces.into_iter().filter(|piece| !piece.is_empty()) {
        message = message.replace(piece, crate::log::mask::REDACTED);
    }
    message
}

#[cfg(test)]
#[path = "hide-tests.rs"]
mod tests;
