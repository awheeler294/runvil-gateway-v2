//! Reading and checking the settings document, moved out of `settings.rs`
//! for the 500-line limit.

use std::path::Path;

use super::problem::Problems;
use super::{Document, SettingsError, expand, hide, model_edits, model_paths, rules, schema, view};

/// The document in `text`, read from `path`, once its references are
/// resolved through `var` and every key is checked ([`super::schema`], [`super::rules`],
/// [`super::model_edits`] against `on_disk`, [`super::model_paths`]), adding to the problems and notes;
/// also whether `[server] api_key` was written at all, and the file as
/// written.
pub(super) fn checked_document(
    path: &Path,
    text: &str,
    var: &dyn Fn(&str) -> Option<String>,
    (problems, notes): (&mut Problems, &mut Vec<String>),
    on_disk: Option<&toml::Table>,
) -> Result<(Document, bool, view::Written), SettingsError> {
    let syntax = |message: String, span: Option<std::ops::Range<usize>>| {
        let message = hide::hide_written_keys(message.trim(), text);
        let message = match span {
            Some(span) => {
                let line = text.get(..span.start).unwrap_or(text).matches('\n').count() + 1;
                format!("line {line}: {message}")
            }
            None => message,
        };
        SettingsError::Parse {
            path: path.to_path_buf(),
            message,
        }
    };
    let mut table: toml::Table =
        toml::from_str(text).map_err(|error| syntax(error.message().to_owned(), error.span()))?;
    let written = view::Written::new(table.clone());
    expand::expand(&mut table, var, problems);
    let key_written = table
        .get("server")
        .and_then(toml::Value::as_table)
        .is_some_and(|server| server.contains_key("api_key"));
    let kept = schema::check(&mut table, problems, notes);
    rules::check(&table, &kept, problems);
    super::online::check(&table, on_disk, &kept, problems);
    model_edits::check(&table, on_disk, &kept, problems);
    // Read after the references are resolved: the message quotes them as
    // written (S-2.12).
    let used = expand::used(&[written.table()], var);
    let document: Document =
        toml::Value::Table(table)
            .try_into()
            .map_err(|error: toml::de::Error| {
                syntax(expand::written_back(error.message(), &used), None)
            })?;
    model_paths::check(&document.local_model, &kept, problems, notes);
    Ok((document, key_written, written))
}
