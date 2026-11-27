//! The aliases in effect (S-9.12): extra names for models, `[[alias]]`
//! entries with `name` and `model`, surrounding spaces removed from both.
//! Their checks are [`super::rules`]'; they take effect at start-up and at
//! each apply (S-2.26), with the rest of the settings in effect.

use toml::{Table, Value};

/// One `[[alias]]` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Alias {
    /// The extra name, trimmed.
    pub(crate) name: String,
    /// The model it names, trimmed (S-9.10 looks it up by exact and
    /// public names only).
    pub(crate) model: String,
}

/// The aliases `entries` give, in the file's order.
pub(crate) fn of(entries: &[Table]) -> Vec<Alias> {
    let text = |entry: &Table, key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    entries
        .iter()
        .map(|entry| Alias {
            name: text(entry, "name"),
            model: text(entry, "model"),
        })
        .collect()
}

#[cfg(test)]
#[path = "alias-tests.rs"]
mod tests;
