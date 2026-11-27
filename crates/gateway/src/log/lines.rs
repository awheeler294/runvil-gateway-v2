//! How lines are returned (S-21.8), for every read and every export: only
//! whole lines (a last line without its line break is held back for the
//! next read), terminal colour codes removed, keys hidden (S-21.11 to
//! S-21.13, S-21.26, S-21.28, S-21.29, [`super::mask`]), and a line longer
//! than 32 KiB given as several lines. Keys are hidden before a long line
//! is cut, so a cut never splits a key into pieces the rules miss.

use super::mask::mask;

/// The longest line returned, in bytes (S-21.8).
pub(crate) const LONG_LINE: usize = 32 * 1024;

/// The whole lines of `bytes` (each without its line break) and how many
/// bytes they take, line breaks included; what follows the last line break
/// is held back.
pub(crate) fn whole(bytes: &[u8]) -> (Vec<&[u8]>, usize) {
    let Some(last) = bytes.iter().rposition(|&byte| byte == b'\n') else {
        return (Vec::new(), 0);
    };
    let used = last + 1;
    let lines = bytes[..last].split(|&byte| byte == b'\n').collect();
    (lines, used)
}

/// Where the first whole line of `bytes` starts, when `bytes` may start in
/// the middle of a line: `bytes` begins with the byte before the place
/// wanted, so a place right after a line break is kept. `None` when it
/// holds no line break.
pub(crate) fn first_line_start(bytes: &[u8]) -> Option<usize> {
    bytes
        .iter()
        .position(|&byte| byte == b'\n')
        .map(|at| at + 1)
}

/// One line of a log as returned: invalid UTF-8 replaced, a trailing
/// carriage return dropped, colour codes removed, keys hidden with
/// `secrets` by value first, then cut into pieces of at most
/// [`LONG_LINE`] bytes.
pub(crate) fn prepare(line: &[u8], secrets: &[String]) -> Vec<String> {
    let text = String::from_utf8_lossy(line);
    let text = text.strip_suffix('\r').unwrap_or(&text);
    let masked = mask(&without_colours(text), secrets);
    cut(&masked)
}

/// `text` without terminal escape sequences: `ESC [` up to its final byte
/// (`@` to `~`), `ESC ]` up to `BEL` or `ESC \`, and `ESC` with the one
/// character after it.
pub(crate) fn without_colours(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// `text` in pieces of at most [`LONG_LINE`] bytes, cut where a character
/// starts; an empty line is one empty piece.
fn cut(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while rest.len() > LONG_LINE {
        let mut at = LONG_LINE;
        while !rest.is_char_boundary(at) {
            at -= 1;
        }
        let (piece, after) = rest.split_at(at);
        pieces.push(piece.to_owned());
        rest = after;
    }
    pieces.push(rest.to_owned());
    pieces
}

#[cfg(test)]
mod tests {
    use super::{first_line_start, whole, without_colours};

    #[test]
    fn s21_8_whole_lines_and_line_starts() {
        assert_eq!(whole(b"a\nb\nhal"), (vec![&b"a"[..], &b"b"[..]], 4));
        assert_eq!(whole(b"half"), (Vec::<&[u8]>::new(), 0));
        assert_eq!(whole(b"\n"), (vec![&b""[..]], 1));
        assert_eq!(first_line_start(b"\nabc"), Some(1));
        assert_eq!(first_line_start(b"xy\nabc"), Some(3));
        assert_eq!(first_line_start(b"xyz"), None);
        // A link's title ends with ESC then a backslash (char 0x5c).
        let text = "\u{1b}[1;31mA\u{1b}[0m\u{1b}]8;;x\u{1b}\u{5c}B\u{1b}(C";
        assert_eq!(without_colours(text), "ABC");
    }
}
