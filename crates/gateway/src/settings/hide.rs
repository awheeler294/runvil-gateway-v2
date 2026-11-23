//! Hiding the secrets written in the settings file from a TOML error
//! message (S-3.15), moved out of `settings.rs` for the 500-line limit.

/// `message` with every value written for an `api_key` or a `token` (the
/// Hugging Face token) in `text` replaced by `<redacted>`, so a TOML error
/// that quotes a wrongly written secret never shows it (S-3.15). Each piece
/// of such a value (between quotes, brackets, commas and spaces) is hidden,
/// longest first.
pub(super) fn hide_written_keys(message: &str, text: &str) -> String {
    let mut pieces: Vec<&str> = Vec::new();
    for line in text.lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let last = name.rsplit('.').next().unwrap_or(name);
        if !matches!(last.trim().trim_matches(['"', '\'']), "api_key" | "token") {
            continue;
        }
        pieces.push(value.trim());
        pieces.extend(
            value
                .split(|c: char| c.is_whitespace() || "\"'[],{}".contains(c))
                .filter(|piece| !piece.is_empty()),
        );
    }
    pieces.sort_by_key(|piece| std::cmp::Reverse(piece.len()));
    let mut message = message.to_owned();
    for piece in pieces.into_iter().filter(|piece| !piece.is_empty()) {
        message = message.replace(piece, crate::log::mask::REDACTED);
    }
    message
}
