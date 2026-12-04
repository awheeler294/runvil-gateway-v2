//! What a chat template says about control words (S-5.23's step 2 to 4):
//! the delimiters in its text and in the string literals of its code
//! (after blanking `{# ... #}` comments), the special-token variables its
//! code names, and the words it builds from pieces. A `[...]` in template
//! code outside string literals is indexing, so only text and string
//! literals are read for delimiters.

/// The most delimiters kept from one template.
const DELIMITER_LIMIT: usize = 4096;

/// The longest name or value a delimiter may hold.
const INNER_LIMIT: usize = 200;

/// The template variables S-5.23's step 3 looks for.
const VARIABLES: [&str; 7] = [
    "bos_token",
    "eos_token",
    "pad_token",
    "unk_token",
    "sep_token",
    "cls_token",
    "mask_token",
];

/// What was read.
#[derive(Debug, Default)]
pub(super) struct Found {
    /// The delimiters, in order of appearance.
    pub(super) delimiters: Vec<String>,
    /// The special-token variables the code names.
    pub(super) variables: Vec<&'static str>,
    /// Whether it builds `<|` + role + `|>` from pieces.
    pub(super) builds_roles: bool,
    /// The `<NAME=` prefixes it builds a name onto.
    pub(super) builds_names: Vec<String>,
}

/// `template` read.
pub(super) fn read(template: &str) -> Found {
    let text = without_comments(template);
    let mut found = Found::default();
    let mut roles = (false, false);
    let mut rest = text.as_str();
    loop {
        let next = ["{{", "{%"]
            .iter()
            .filter_map(|open| rest.find(open).map(|at| (at, *open)))
            .min();
        let Some((at, open)) = next else {
            chunk(&mut found, rest, &mut roles);
            break;
        };
        chunk(&mut found, &rest[..at], &mut roles);
        let close = if open == "{{" { "}}" } else { "%}" };
        let body = &rest[at + 2..];
        let used = code(&mut found, body, close, &mut roles);
        rest = &body[used..];
    }
    found.builds_roles = roles.0 && roles.1;
    found
}

/// `template` without its `{# ... #}` comments.
fn without_comments(template: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("{#") {
        out.push_str(&rest[..at]);
        match rest[at..].find("#}") {
            Some(end) => rest = &rest[at + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Reads the code `body` up to `close`; the bytes used, `close` included.
fn code(found: &mut Found, body: &str, close: &str, roles: &mut (bool, bool)) -> usize {
    let mut quote: Option<char> = None;
    let (mut literal, mut ident) = (String::new(), String::new());
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        if let Some(open) = quote {
            if c == '\\' {
                literal.extend(chars.next().map(|(_, escaped)| escaped));
            } else if c == open {
                quote = None;
                chunk(found, &literal, roles);
                literal.clear();
            } else {
                literal.push(c);
            }
            continue;
        }
        if c == '\'' || c == '"' {
            variable(found, &mut ident);
            quote = Some(c);
        } else if body[at..].starts_with(close) {
            variable(found, &mut ident);
            return at + close.len();
        } else if c.is_alphanumeric() || c == '_' {
            ident.push(c);
        } else {
            variable(found, &mut ident);
        }
    }
    if quote.is_some() {
        chunk(found, &literal, roles);
    }
    variable(found, &mut ident);
    body.len()
}

/// Notes `ident` when it is one of the special-token variables.
fn variable(found: &mut Found, ident: &mut String) {
    if let Some(name) = VARIABLES.iter().find(|name| **name == ident.as_str())
        && !found.variables.contains(name)
    {
        found.variables.push(name);
    }
    ident.clear();
}

/// Reads one piece of text (template text outside code, or a string
/// literal): its delimiters, and whether it ends a built word's start or
/// starts a built word's end.
fn chunk(found: &mut Found, text: &str, roles: &mut (bool, bool)) {
    if found.delimiters.len() < DELIMITER_LIMIT {
        delimiters(text, &mut found.delimiters);
    }
    roles.0 |= text.ends_with("<|");
    roles.1 |= text.starts_with("|>");
    if let Some(at) = text.rfind('<') {
        let tail = &text[at..];
        let name = tail.strip_prefix('<').and_then(|t| t.strip_suffix('='));
        if name.is_some_and(|name| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }) && !found.builds_names.iter().any(|known| known == tail)
            && found.builds_names.len() < DELIMITER_LIMIT
        {
            found.builds_names.push(tail.to_owned());
        }
    }
}

/// Adds the delimiters in `text` to `out`.
fn delimiters(text: &str, out: &mut Vec<String>) {
    let mut at = 0;
    while at < text.len() && out.len() < DELIMITER_LIMIT {
        let rest = &text[at..];
        let found = match rest.chars().next() {
            Some('<') => angle(rest),
            Some('[') => square(rest),
            _ => None,
        };
        if let Some(length) = found {
            out.push(rest[..length].to_owned());
            at += length;
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
}

/// The length of the `<...>` delimiter at the start of `rest`.
fn angle(rest: &str) -> Option<usize> {
    double(rest)
        .or_else(|| attributes(rest))
        .or_else(|| plain(rest))
}

/// `<<NAME>>`.
fn double(rest: &str) -> Option<usize> {
    let inner = rest.strip_prefix("<<")?;
    let name: usize = inner
        .chars()
        .take(INNER_LIMIT)
        .take_while(|c| !c.is_whitespace() && !matches!(c, '<' | '>'))
        .map(char::len_utf8)
        .sum();
    (name > 0 && inner[name..].starts_with(">>")).then_some(2 + name + 2)
}

/// `<...>` with no spaces or quotes inside.
fn plain(rest: &str) -> Option<usize> {
    let inner = &rest[1..];
    let name: usize = inner
        .chars()
        .take(INNER_LIMIT)
        .take_while(|c| !c.is_whitespace() && !matches!(c, '<' | '>' | '"' | '\''))
        .map(char::len_utf8)
        .sum();
    (name > 0 && inner[name..].starts_with('>')).then_some(1 + name + 1)
}

/// `<name attr="value" ...>`.
fn attributes(rest: &str) -> Option<usize> {
    let word = |text: &str| -> usize {
        text.chars()
            .take(INNER_LIMIT)
            .take_while(|c| !c.is_whitespace() && !"=\"'<>".contains(*c))
            .map(char::len_utf8)
            .sum()
    };
    let mut at = 1;
    let name = word(&rest[at..]);
    if name == 0 {
        return None;
    }
    at += name;
    let mut count = 0;
    loop {
        let spaces = rest[at..].bytes().take_while(|byte| *byte == b' ').count();
        if spaces == 0 {
            break;
        }
        let attribute = word(&rest[at + spaces..]);
        let after = at + spaces + attribute;
        if attribute == 0 || !rest[after..].starts_with("=\"") {
            return None;
        }
        let value = rest[after + 2..]
            .chars()
            .take(INNER_LIMIT)
            .take_while(|c| !matches!(c, '"' | '<' | '>'))
            .map(char::len_utf8)
            .sum::<usize>();
        let end = after + 2 + value;
        if !rest[end..].starts_with('"') {
            return None;
        }
        at = end + 1;
        count += 1;
    }
    (count > 0 && rest[at..].starts_with('>')).then_some(at + 1)
}

/// The length of the `[NAME]` delimiter at the start of `rest`.
fn square(rest: &str) -> Option<usize> {
    let inner = &rest[1..];
    let name: usize = inner
        .chars()
        .take(INNER_LIMIT)
        .take_while(|c| !c.is_whitespace() && !matches!(c, '[' | ']'))
        .map(char::len_utf8)
        .sum();
    (name > 0 && inner[name..].starts_with(']')).then_some(1 + name + 1)
}

#[cfg(test)]
#[path = "template-tests.rs"]
mod tests;
