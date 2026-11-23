//! `${NAME}` references in the settings file's text values (S-2.3): each
//! is replaced by the environment variable `NAME`, and `$$` is one `$`.
//! References are resolved after the file is read, and only in text
//! values, never in keys or comments. An unclosed `${` and a variable that
//! is not set are problems (S-2.5); an empty variable is set.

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
