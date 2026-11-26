//! How a connection's key reads (S-16.26, S-2.12, S-2.14): `status` and
//! `hint`, now ([`of`]) and once the staged edit is applied ([`staged`]),
//! as every secret reads ([`crate::settings::resources::secrets`]).

use std::path::Path;

use toml::Table;

use crate::settings::resources::secrets::{Name, state_in, will_be};
use crate::settings::store::{Saved, Store};
use crate::settings::view::secrets::Status;

/// The key of the connection `id` in the settings file `table`, with the
/// saved keys `saved`: its `status` and `hint`, read as S-2.2 orders them
/// (the file's value, `${NAME}` resolved through `var`, else the saved
/// key, S-2.14). A blank or unresolved value falls through to the saved
/// key, as a chat finds it (S-2.2; decision 448).
pub(crate) fn of(
    table: &Table,
    saved: &Saved,
    id: &str,
    var: &dyn Fn(&str) -> Option<String>,
) -> (Status, Option<String>) {
    let state = state_in(table, saved, &Name::Endpoint(id.to_owned()), var);
    (state.status, state.hint)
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
    let (table, saved) = will_be(settings_file, store)?;
    Ok(of(&table, &saved, id, var))
}

#[cfg(test)]
#[path = "keys-tests.rs"]
mod tests;
