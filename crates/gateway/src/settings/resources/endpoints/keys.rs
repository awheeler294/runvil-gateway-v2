//! How a connection's key reads (S-16.26, S-2.12, S-2.14): `status` and
//! `hint`, now ([`of`]) and once the staged edit is applied ([`staged`]).

use std::path::Path;

use toml::Table;

use crate::settings::stage::files;
use crate::settings::store::{Saved, Status as Stored, Store};
use crate::settings::view::secrets::{Status, hint};

/// The key of the connection `id` in the settings file `table`, with the
/// saved keys `saved`: its `status` and `hint`, read as S-2.2 orders them
/// (the file's value, `${NAME}` resolved through `var`, else the saved
/// key, S-2.14).
pub(crate) fn of(
    table: &Table,
    saved: &Saved,
    id: &str,
    var: &dyn Fn(&str) -> Option<String>,
) -> (Status, Option<String>) {
    let entry = table
        .get("endpoint")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .find(|entry| entry.get("id").and_then(toml::Value::as_str) == Some(id));
    let written = entry
        .and_then(|entry| entry.get("api_key"))
        .and_then(toml::Value::as_str)
        .and_then(|value| crate::settings::expand::resolve(value, var).ok())
        .filter(|value| !value.trim().is_empty());
    if let Some(value) = written {
        return (Status::Set, hint(Some(value.trim())));
    }
    // A blank or unresolved value falls through to the saved key, as a
    // chat finds it (S-2.2; decision 448).
    match saved.status(&format!("endpoint.{id}.api_key")) {
        Some(Stored::Set(key)) => (Status::Set, hint(Some(key.as_str()))),
        Some(Stored::Reenter(_)) => (Status::Reenter, None),
        None => (Status::Missing, None),
    }
}

/// [`of`] for the settings as they will be once the staged edit is
/// applied: the staged file with the staged keys, else the file on disk
/// with the saved keys.
///
/// # Errors
///
/// Why, when a file cannot be read.
pub(crate) fn staged(
    settings_file: &Path,
    store: &Store,
    id: &str,
    var: &dyn Fn(&str) -> Option<String>,
) -> Result<(Status, Option<String>), String> {
    let (text, saved) = match files::staged_edit(settings_file, store)? {
        Some((text, Some(_))) => (text, store.read_next()),
        Some((text, None)) => (text, store.read()),
        None => {
            let text = std::fs::read_to_string(settings_file)
                .map_err(|error| format!("{} cannot be read: {error}", settings_file.display()))?;
            (text, store.read())
        }
    };
    let table: Table = text
        .parse()
        .map_err(|_| format!("{} is not valid TOML", settings_file.display()))?;
    Ok(of(&table, &saved, id, var))
}

#[cfg(test)]
#[path = "keys-tests.rs"]
mod tests;
