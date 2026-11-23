//! A list's length as one Windows command line (S-11.15, step 4): each item
//! quoted the Windows way, the items joined by single spaces.

/// `item` quoted the Windows way: in quotes when it has a space or tab or
/// is empty; a quote preceded by a backslash; backslashes before a quote,
/// or before the closing quote, doubled.
pub(crate) fn quoted(item: &str) -> String {
    let wrap = item.is_empty() || item.contains([' ', '\t']);
    let mut out = String::with_capacity(item.len() + 2);
    if wrap {
        out.push('"');
    }
    let mut backslashes = 0_usize;
    for c in item.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    if wrap {
        out.push_str(&"\\".repeat(backslashes * 2));
        out.push('"');
    } else {
        out.push_str(&"\\".repeat(backslashes));
    }
    out
}

/// The length of `list` as one Windows command line, in characters.
pub(crate) fn command_line_length(list: &[String]) -> usize {
    let items: usize = list.iter().map(|item| quoted(item).chars().count()).sum();
    items + list.len().saturating_sub(1)
}
