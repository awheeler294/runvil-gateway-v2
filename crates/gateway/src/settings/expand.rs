//! `${NAME}` references in the settings file's text values (S-2.3): each
//! is replaced by the environment variable `NAME`, and `$$` is one `$`.
//! References are resolved after the file is read, and only in text
//! values, never in keys or comments. An unclosed `${` and a variable that
//! is not set are problems (S-2.5); an empty variable is set.
//!
//! A check's message quotes a value as written, never what a reference
//! gives (S-2.12): each value a reference gave is written back as the
//! reference in every message ([`used`], [`written_back`]).

use std::cell::RefCell;

use toml::{Table, Value};

use super::problem::{Place, Problems};

/// Resolves every reference in `document`'s text values through `var`,
/// adding a problem for each one that cannot be.
pub(super) fn expand(
    document: &mut Table,
    var: &dyn Fn(&str) -> Option<String>,
    problems: &mut Problems,
) {
    for (key, value) in document.iter_mut() {
        expand_value(value, (key, &Place::key(&[key])), var, problems);
    }
}

/// [`expand`] for one value, found at `at` (named so in messages) and
/// `place`.
fn expand_value(
    value: &mut Value,
    (at, place): (&str, &Place),
    var: &dyn Fn(&str) -> Option<String>,
    problems: &mut Problems,
) {
    match value {
        Value::String(text) => match resolve(text, var) {
            Ok(resolved) => *text = resolved,
            Err(problem) => problems.at(place.clone(), format!("{problem} (in {at})")),
        },
        Value::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                let named = format!("{at}[{}]", index + 1);
                expand_value(item, (&named, &place.clone().at(index)), var, problems);
            }
        }
        Value::Table(table) => {
            for (key, item) in table.iter_mut() {
                let named = format!("{at}.{key}");
                expand_value(item, (&named, &place.clone().then(key)), var, problems);
            }
        }
        _ => {}
    }
}

/// `text` with its references resolved through `var`, or why it cannot be.
pub(super) fn resolve(text: &str, var: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut resolved = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(dollar) = rest.find('$') {
        resolved.push_str(&rest[..dollar]);
        let after = &rest[dollar + 1..];
        if let Some(after) = after.strip_prefix('$') {
            resolved.push('$');
            rest = after;
        } else if let Some(inside) = after.strip_prefix('{') {
            let Some(end) = inside.find('}') else {
                return Err("a ${ is not closed with }".to_owned());
            };
            let name = &inside[..end];
            match var(name) {
                Some(value) => resolved.push_str(&value),
                None => return Err(format!("the variable {name} is not set")),
            }
            rest = &inside[end + 1..];
        } else {
            resolved.push('$');
            rest = after;
        }
    }
    resolved.push_str(rest);
    Ok(resolved)
}

/// The names of the variables `value`'s texts refer to, added to `names`.
fn names_in(value: &Value, names: &RefCell<Vec<String>>) {
    match value {
        Value::String(text) => {
            // Read as `resolve` reads it; the values given are thrown away.
            let _ = resolve(text, &|name| {
                names.borrow_mut().push(name.to_owned());
                Some(String::new())
            });
        }
        Value::Array(items) => items.iter().for_each(|item| names_in(item, names)),
        Value::Table(table) => table.values().for_each(|item| names_in(item, names)),
        _ => {}
    }
}

/// Each value (not empty) the references in `tables`' texts are given by
/// `var`, with the reference that gave it (`${NAME}`): what
/// [`written_back`] puts back.
pub(crate) fn used(
    tables: &[&Table],
    var: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let names = RefCell::new(Vec::new());
    for table in tables {
        table.values().for_each(|value| names_in(value, &names));
    }
    let mut names = names.into_inner();
    names.sort();
    names.dedup();
    let mut used: Vec<(String, String)> = names
        .into_iter()
        .filter_map(|name| {
            let value = var(&name).filter(|value| !value.is_empty())?;
            Some((value, format!("${{{name}}}")))
        })
        .collect();
    used.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
    used
}

/// `message` with each value of `used` written back as its reference, in
/// one pass, the longest value first where several start at the same
/// place; a `${...}` already in the message is kept as it is.
pub(crate) fn written_back(message: &str, used: &[(String, String)]) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(next) = rest.chars().next() {
        if let Some((value, reference)) = used
            .iter()
            .filter(|(value, _)| rest.starts_with(value.as_str()))
            .max_by_key(|(value, _)| value.len())
        {
            out.push_str(reference);
            rest = &rest[value.len()..];
        } else if let Some(end) = rest.strip_prefix("${").and_then(|inside| inside.find('}')) {
            out.push_str(&rest[..end + 3]);
            rest = &rest[end + 3..];
        } else {
            out.push(next);
            rest = &rest[next.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
#[path = "expand-tests.rs"]
mod tests;
