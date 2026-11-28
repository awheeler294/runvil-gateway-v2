//! Reviewing a staged edit (S-2.8): `GET /admin/config-pending` shows what
//! applying would change, one row per changed setting or entry
//! ([`rows`]), and `GET /admin/config-dirty` cheaply says whether anything
//! is staged, checking nothing. Keys show only as `"***"` or null. Each
//! row says who staged it ([`by`], E-1.15), and the review says whether
//! `gateway.toml` was edited by hand since the edit was staged (E-1.3).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};
use toml::Table;

use super::files;
use crate::settings::profiles::{self, Saved as SavedProfile};
use crate::settings::store::{Raw, Store};
use crate::settings::view::config::{Values, add_saved_as, object_as};
use crate::settings::view::entries::Entry;
use crate::settings::view::secrets::STARS;
use crate::settings::view::{Staging, View};

pub(crate) mod by;
pub(crate) mod rows;

/// `GET /admin/config-pending`'s answer, read now (S-2.8), with the
/// running profile `running_profile`: the revision first, then the
/// content, so a change in between leaves the revision stale and the next
/// write is refused (E-1.2). `between` runs between the two reads (a test
/// hook).
pub(crate) fn pending_now(
    view: &View,
    staging: &Staging,
    running_profile: Option<&str>,
    between: &dyn Fn(),
) -> Result<Pending, String> {
    let revision = view.revision();
    between();
    let settings = view.report().settings(&|name| std::env::var_os(name));
    let mut pending = pending(&Review {
        settings_file: view.settings_file(),
        store: &staging.store,
        state_file: &staging.state_file,
        running: staging.live.get().written.table(),
        settings: &settings,
        running_profile,
    })?;
    pending.revision = revision;
    Ok(pending)
}

/// `GET /admin/config-dirty`'s answer, read now (S-2.8): the revision
/// first, then the content, as [`pending_now`]. `between` runs between
/// the two reads (a test hook).
pub(crate) fn dirty_now(
    view: &View,
    staging: &Staging,
    between: &dyn Fn(),
) -> Result<Dirty, String> {
    let revision = view.revision();
    between();
    let mut found = dirty(view.settings_file(), &staging.store)?;
    found.revision = revision;
    Ok(found)
}

/// `GET /admin/config-pending`'s answer (S-2.8).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "PendingConfig")]
#[expect(
    clippy::struct_field_names,
    reason = "the spec names the field `pending` (S-2.8)"
)]
pub(crate) struct Pending {
    /// Whether an edit is staged.
    pub(crate) pending: bool,
    /// The staged settings file, shaped as `get_config`'s `config`; null
    /// when nothing is staged.
    #[schemars(schema_with = "crate::http::registry::operation::settings_file_or_null")]
    pub(crate) config: Option<Map<String, Value>>,
    /// One row per changed setting or entry.
    pub(crate) changes: Vec<rows::Change>,
    /// Whether a change takes effect only at the next start.
    pub(crate) restart_required: bool,
    /// The saved profile selection, whatever profile is running.
    pub(crate) profile: Profile,
    /// Whether `gateway.toml` was changed by hand since the edit was
    /// staged, so the apply is refused until it is staged again or reverted
    /// (E-1.3); false when nothing is staged.
    pub(crate) file_changed_since_staged: bool,
    /// The settings' revision (E-1.1), also in `ETag`.
    pub(crate) revision: String,
}

/// The saved profile selection (C-12.2).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "PendingProfile")]
pub(crate) struct Profile {
    /// The profile saved in `gateway.state.toml`, or null.
    pub(crate) active_profile: Option<String>,
}

/// `GET /admin/config-dirty`'s answer (S-2.8).
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "ConfigDirty")]
#[expect(
    clippy::struct_field_names,
    reason = "the spec names the field `dirty` (S-2.8)"
)]
pub(crate) struct Dirty {
    /// Whether anything is staged.
    pub(crate) dirty: bool,
    /// The settings files that have a staged edit.
    pub(crate) files: Vec<String>,
    /// The top-level sections the staged edit changes, sorted.
    pub(crate) sections: Vec<String>,
    /// The settings' revision (E-1.1), also in `ETag`; it changes whenever
    /// the settings or the staged edit change.
    pub(crate) revision: String,
}

/// What a review reads.
pub(crate) struct Review<'a> {
    /// The settings file.
    pub(crate) settings_file: &'a Path,
    /// The saved keys.
    pub(crate) store: &'a Store,
    /// `gateway.state.toml`, the saved profile selection.
    pub(crate) state_file: &'a Path,
    /// The settings file as written at start-up: what runs.
    pub(crate) running: &'a Table,
    /// Each setting's entry, with its value in effect.
    pub(crate) settings: &'a BTreeMap<String, Entry>,
    /// The profile running.
    pub(crate) running_profile: Option<&'a str>,
}

/// A table as `GET /admin/config` shows it (`json`, its header and `env`
/// values as `values` gives them), with each key of `keys` shown where
/// the file has none as `"***"` followed by `mark`'s text for it.
fn shown(
    (table, values): (&Table, Values),
    keys: &[Raw],
    mark: &dyn Fn(&Raw) -> String,
) -> Map<String, Value> {
    let mut json = object_as(table, &|text| text.to_owned(), values);
    let saved: Vec<(String, String)> = keys
        .iter()
        .map(|raw| (raw.setting().to_owned(), format!("{STARS}{}", mark(raw))))
        .collect();
    add_saved_as(&mut json, &saved);
    json
}

/// `table` as `GET /admin/config` shows it, with `keys` marked so two
/// saves of a key differ, and header and `env` values as written (the
/// rows hide them): what the rows compare.
pub(crate) fn marked(table: &Table, keys: &[Raw]) -> Map<String, Value> {
    shown((table, Values::Written), keys, &Raw::mark)
}

/// The rows of the staged file `staged` with the keys `future` against
/// what runs (`review`, with the saved keys `applied`), each credited as
/// `who` says (E-1.15; null without it), and each row of a connection
/// that will have no key once applied marked `needs_secret` (E-3.5).
pub(crate) fn rows_of(
    review: &Review<'_>,
    applied: &[Raw],
    (staged, future): (&Table, &[Raw]),
    who: Option<&by::Who>,
) -> Vec<rows::Change> {
    let running = marked(review.running, applied);
    let pending = marked(staged, future);
    let context = rows::Context {
        settings: review.settings,
        running_profile: review.running_profile,
    };
    let mut changes = rows::changes(&running, &pending, &context);
    for change in &mut changes {
        change.staged_by = who.and_then(|who| who.of(&change.segments));
        change.needs_secret = needs_secret(staged, future, &change.segments);
    }
    changes
}

/// Whether the change at `segments` is about a connection (`endpoint.<id>`)
/// still in the staged file `staged` with no key there and none in the
/// keys `future`: its key will be `missing` once applied (E-1.15, E-3.5).
fn needs_secret(staged: &Table, future: &[Raw], segments: &[String]) -> bool {
    let [section, id, ..] = segments else {
        return false;
    };
    if section != "endpoint" {
        return false;
    }
    let entry = staged
        .get("endpoint")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .find(|entry| entry.get("id").and_then(toml::Value::as_str) == Some(id.as_str()));
    let Some(entry) = entry else {
        return false;
    };
    let written = entry
        .get("api_key")
        .and_then(toml::Value::as_str)
        .is_some_and(|key| !key.trim().is_empty());
    let saved = format!("endpoint.{id}.api_key");
    !written && !future.iter().any(|raw| raw.setting() == saved)
}

/// The rows from what runs to the settings as they will be (E-1.6): the
/// staged edit, else `gateway.toml` as it is now, so a hand edit not yet
/// in effect shows too; with the running profile `running_profile`. Why,
/// when a file cannot be read.
pub(crate) fn rows_now(
    view: &View,
    staging: &Staging,
    running_profile: Option<&str>,
) -> Result<Vec<rows::Change>, String> {
    let settings_file = view.settings_file();
    let settings = view.report().settings(&|name| std::env::var_os(name));
    let live = staging.live.get();
    let review = Review {
        settings_file,
        store: &staging.store,
        state_file: &staging.state_file,
        running: live.written.table(),
        settings: &settings,
        running_profile,
    };
    files::drop_stale(settings_file, &staging.store)?;
    let applied = staging.store.raw().unwrap_or_default();
    let (table, staged_keys) = match staged_table(settings_file)? {
        Some(staged) => {
            let edit = files::staged_edit(settings_file, &staging.store)?;
            (staged, edit.and_then(|(_, keys)| keys))
        }
        None => (
            crate::settings::view::config::read_text(settings_file)?.1,
            None,
        ),
    };
    let future = staged_keys.as_deref().unwrap_or(&applied);
    Ok(rows_of(&review, &applied, (&table, future), None))
}

/// The staged settings file's table, `None` when nothing is staged; why,
/// when it cannot be read.
fn staged_table(settings_file: &Path) -> Result<Option<Table>, String> {
    files::read_next(settings_file)?
        .map(|text| {
            text.parse::<Table>().map_err(|_| {
                format!(
                    "{} is not valid TOML",
                    files::next_file(settings_file).display()
                )
            })
        })
        .transpose()
}

/// The staged edit as `GET /admin/config` shows a file, keys as `"***"`
/// (what a resource route changes, E-1.6); `None` when nothing is staged;
/// why, when a staged file cannot be read.
pub(crate) fn staged_config(
    settings_file: &Path,
    store: &Store,
) -> Result<Option<Map<String, Value>>, String> {
    files::drop_stale(settings_file, store)?;
    let Some(staged) = staged_table(settings_file)? else {
        return Ok(None);
    };
    let applied = store.raw().unwrap_or_default();
    let keys = files::staged_edit(settings_file, store)?.and_then(|(_, keys)| keys);
    let future = keys.as_deref().unwrap_or(&applied);
    Ok(Some(shown((&staged, Values::Hidden), future, &|_| {
        String::new()
    })))
}

/// The review of the staged edit (S-2.8); why, when a staged file cannot
/// be read (`pending_config_error`).
pub(crate) fn pending(review: &Review<'_>) -> Result<Pending, String> {
    let active_profile = match profiles::read_saved(review.state_file) {
        SavedProfile::Named(name) => Some(name),
        _ => None,
    };
    let profile = Profile { active_profile };
    files::drop_stale(review.settings_file, review.store)?;
    let Some(staged) = staged_table(review.settings_file)? else {
        return Ok(Pending {
            pending: false,
            config: None,
            changes: Vec::new(),
            restart_required: false,
            profile,
            file_changed_since_staged: false,
            revision: String::new(),
        });
    };
    let applied = review.store.raw().unwrap_or_default();
    let (text, staged_keys) = files::staged_edit(review.settings_file, review.store)?
        .map_or((None, None), |(text, keys)| (Some(text), keys));
    let future = staged_keys.as_deref().unwrap_or(&applied);
    let config = shown((&staged, Values::Hidden), future, &|_| String::new());
    let (who, file_changed_since_staged) = match &text {
        Some(text) => (
            files::who_for(review.settings_file, text)?,
            changed_since(review.settings_file, text)?,
        ),
        None => (None, false),
    };
    let changes = rows_of(review, &applied, (&staged, future), who.as_ref());
    let restart_required = changes.iter().any(rows::Change::needs_restart);
    Ok(Pending {
        pending: true,
        config: Some(config),
        changes,
        restart_required,
        profile,
        file_changed_since_staged,
        revision: String::new(),
    })
}

/// Whether `gateway.toml` (`settings_file`) differs from the one the staged
/// file `text` was made from (E-1.3); a settings file that cannot be read
/// counts as changed, as the apply cannot be made then either. Why, when
/// the record cannot be read.
fn changed_since(settings_file: &Path, text: &str) -> Result<bool, String> {
    match crate::settings::view::config::read_text(settings_file) {
        Ok((now, _)) => files::staged_from(settings_file, text, &now).map(|from| !from),
        Err(_) => Ok(true),
    }
}

/// Whether anything is staged, for `settings_file` and `store`, checking
/// nothing (S-2.8); why, when a staged file cannot be read.
pub(crate) fn dirty(settings_file: &Path, store: &Store) -> Result<Dirty, String> {
    let staged = staged_table(settings_file)?;
    // Dirty checks nothing (S-2.8): an edit a review would call incomplete
    // is still staged, so the page can offer Revert.
    let staged_keys = match files::staged_edit(settings_file, store) {
        Ok(edit) => edit.and_then(|(_, keys)| keys),
        Err(why) if why == files::INCOMPLETE => None,
        Err(why) => return Err(why),
    };
    let mut files = Vec::new();
    let mut sections = BTreeSet::new();
    if let Some(staged) = &staged {
        files.push(settings_file.display().to_string());
        let disk = crate::settings::view::config::read_text(settings_file)
            .map_or_else(|_| Table::new(), |(_, table)| table);
        for name in staged.keys().chain(disk.keys()) {
            if staged.get(name) != disk.get(name) {
                sections.insert(name.clone());
            }
        }
    }
    if let Some(next) = &staged_keys {
        files.push(store.file().display().to_string());
        let applied = store.raw().unwrap_or_default();
        let marks = |keys: &[Raw]| -> BTreeSet<(String, String)> {
            keys.iter()
                .map(|raw| (raw.setting().to_owned(), raw.mark()))
                .collect()
        };
        let (before, after) = (marks(&applied), marks(next));
        for (setting, _) in before.symmetric_difference(&after) {
            let section = setting.split('.').next().unwrap_or_default();
            sections.insert(section.to_owned());
        }
    }
    Ok(Dirty {
        dirty: !files.is_empty(),
        files,
        sections: sections.into_iter().collect(),
        revision: String::new(),
    })
}
