//! S-23.9 step 4's text rule, in the spec's order: markup removed, spaces
//! collapsed, character references decoded, then cut to a number of
//! characters (not bytes), with no mark added where it was cut.
//!
//! Markup is a `<` followed by a letter, `/`, `!` or `?`, up to the next
//! `>`; it is removed with nothing in its place, so `<b>Rust</b>acean`
//! reads `Rustacean`, and a lone `<` (as in `1 < 2`) stays. Character
//! references (decision 494): numeric ones (`&#39;`, `&#x27;`) and the
//! common named ones (`&amp; &lt; &gt; &quot; &apos; &nbsp;`, the
//! typographic quotes and dashes, `&hellip;`); an unknown or broken one,
//! or a numeric one for a control character, is left as written. Each is decoded once, so `&amp;lt;` reads `&lt;`.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the search route uses it (milestone 16.27)")
)]

/// The named references decoded (decision 494).
const NAMED: [(&str, char); 13] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("hellip", '\u{2026}'),
];

/// The longest reference's text between `&` and `;` looked at.
const LONGEST: usize = 10;

/// `raw` cleaned and cut to `limit` characters.
pub(crate) fn cleaned(raw: &str, limit: usize) -> String {
    let collapsed = without_markup(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    decoded(&collapsed).chars().take(limit).collect()
}

/// `raw` with its markup removed.
fn without_markup(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('<') {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let opens_tag = from
            .chars()
            .nth(1)
            .is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?'));
        if !opens_tag {
            out.push('<');
            rest = from.get(1..).unwrap_or_default();
            continue;
        }
        // No `>` left means no later `<` can close either: the rest stays
        // as written, in one pass.
        let Some(end) = from.find('>') else {
            rest = from;
            break;
        };
        rest = from.get(end + 1..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// `text` with its character references decoded.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let after = from.get(1..).unwrap_or_default();
        let meant = after
            .char_indices()
            .take(LONGEST + 1)
            .find(|&(_, c)| c == ';')
            .and_then(|(end, _)| Some((reference(after.get(..end)?)?, end)));
        if let Some((c, end)) = meant {
            out.push(c);
            rest = after.get(end + 1..).unwrap_or_default();
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The character the reference `name` (between `&` and `;`) stands for.
fn reference(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let value = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        // `from_str_radix` and `parse` accept a leading `+`; a reference
        // does not.
        if number.contains('+') {
            return None;
        }
        // A control character (tab and newline too: decoding comes after
        // the spaces are collapsed) is left as written.
        return char::from_u32(value).filter(|c| !c.is_control());
    }
    NAMED
        .iter()
        .find(|(known, _)| *known == name)
        .map(|&(_, c)| c)
}

#[cfg(test)]
#[path = "text-tests.rs"]
mod tests;
