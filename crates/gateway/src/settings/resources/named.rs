//! Lists of named entries (E-1.6): `[[alias]]` (E-1.11), `[[profile]]`
//! (E-1.12) and `[[model]]` (E-1.9, [`super::online_models`]) entries read and changed one at a time, on the settings as a
//! resource route changes them ([`super::current`]: the staged edit, else
//! `gateway.toml`, as `GET /admin/config` shows them). They follow the
//! local model entries' rules (E-1.8, decisions 417 and 418):
//!
//! - `POST` adds an entry at the end; a name an entry of the same list
//!   already has is 409 (`alias_exists`, `profile_exists`).
//! - `PUT` replaces one entry whole, `PATCH` merges a patch into it
//!   (RFC 7396). A name in the body other than the entry's is 400: an
//!   entry is never renamed (add a new one and remove the old).
//! - `DELETE` removes the entry; nothing else in the settings names an
//!   alias or a profile (the saved profile selection is
//!   `gateway.state.toml`, which a removal leaves alone, E-1.12). A list
//!   left empty goes.
//! - No such entry is 404 (`alias_not_found`, `profile_not_found`); an
//!   entry the staged edit removes is not in the settings a write changes,
//!   so a write to it is 404 too.
//! - A hand-written list that is not a list of entries is refused (422),
//!   never replaced.
//! - Reads list each entry with `pending`, how it differs from what runs;
//!   an entry gone once applied is listed last as `removed`.
//!
//! Alias names are matched with spaces trimmed and letter case ignored, as
//! S-9.12 compares them; profile names exactly, as S-2.5 does. The routes
//! are [`routes`].

use axum::http::StatusCode;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::merge_patch;
use crate::http::error::{ApiError, ErrorItem, ErrorType};
use crate::settings::stage::review::rows::Change;

pub(crate) mod routes;

/// The OpenAPI document's words on a staging write's checks, revision and
/// dry run, shared by the alias and profile writes.
macro_rules! staging_words {
    () => {
        "Every check of stage_config is made and a refusal stages nothing; nothing takes effect until apply_staged_config. \
         Send the revision you read (?revision= or If-Match); with ?dry_run=true it stages nothing and answers the changes the review would then show."
    };
}
pub(crate) use staging_words;

/// The answers of one list's single-entry routes, for the OpenAPI document:
/// `noun` names one entry in the field descriptions ("The alias as staged.").
macro_rules! resource_named_dtos {
    (
        item: $item:ty,
        field: $field:ident,
        noun: $noun:literal,
        one_doc: $one_doc:literal,
        removed_doc: $removed_doc:literal,
        removed_answer_doc: $removed_answer_doc:literal,
        removed_field_doc: $removed_field_doc:literal,
        one_rename: $one_rename:literal,
        staged_rename: $staged_rename:literal,
        removed_rename: $removed_rename:literal,
        $(removed_extra: ($(#[doc = $extra_doc:literal] $extra_field:ident: $extra_ty:ty),*),)?
        removed_staged_rename: $removed_staged_rename:literal,
        write_result_rename: $write_result_rename:literal,
        remove_result_rename: $remove_result_rename:literal
    ) => {
        #[doc = $one_doc]
        #[derive(Debug, Serialize, JsonSchema)]
        #[schemars(rename = $one_rename)]
        pub(crate) struct OneAnswer {
            /// The settings' revision (E-1.1), also in `ETag`.
            pub(crate) revision: String,
            #[doc = concat!("The ", $noun, " as it will be once applied.")]
            pub(crate) $field: $item,
            #[doc = concat!("The ", $noun, " as in effect now; null when it does not run.")]
            pub(crate) running: Option<Map<String, Value>>,
        }

        /// A write's answer (E-1.6).
        #[derive(Debug, Serialize, JsonSchema)]
        #[schemars(rename = $staged_rename)]
        pub(crate) struct StagedAnswer {
            /// Each staged file written.
            pub(crate) staged: Vec<String>,
            /// The settings' revision after the write (E-1.1).
            pub(crate) revision: String,
            #[doc = concat!("The ", $noun, " as staged.")]
            pub(crate) $field: $item,
        }

        #[doc = $removed_doc]
        #[derive(Debug, Serialize, JsonSchema)]
        #[schemars(rename = $removed_rename)]
        pub(crate) struct Removed {
            #[doc = concat!("The ", $noun, "'s name, as it was written.")]
            pub(crate) $field: String,
            $($(#[doc = $extra_doc] $extra_field: $extra_ty),*)?
        }

        #[doc = $removed_answer_doc]
        #[derive(Debug, Serialize, JsonSchema)]
        #[schemars(rename = $removed_staged_rename)]
        pub(crate) struct RemovedAnswer {
            /// Each staged file written.
            pub(crate) staged: Vec<String>,
            /// The settings' revision after the write (E-1.1).
            pub(crate) revision: String,
            #[doc = $removed_field_doc]
            pub(crate) removed: Removed,
        }

        /// A write's answers, for the OpenAPI document only.
        #[derive(Serialize, JsonSchema)]
        #[serde(untagged)]
        #[schemars(rename = $write_result_rename)]
        #[expect(
            dead_code,
            reason = "only described in the OpenAPI document; the routes send DryRunAnswer or StagedAnswer"
        )]
        pub(crate) enum WriteResult {
            #[doc = concat!("The ", $noun, " is staged.")]
            Staged(StagedAnswer),
            /// A dry run: nothing is staged.
            DryRun(DryRunAnswer),
        }

        /// A removal's answers, for the OpenAPI document only.
        #[derive(Serialize, JsonSchema)]
        #[serde(untagged)]
        #[schemars(rename = $remove_result_rename)]
        #[expect(
            dead_code,
            reason = "only described in the OpenAPI document; the routes send DryRunAnswer or RemovedAnswer"
        )]
        pub(crate) enum RemoveResult {
            /// The removal is staged.
            Removed(RemovedAnswer),
            /// A dry run: nothing is staged.
            DryRun(DryRunAnswer),
        }
    };
}
pub(crate) use resource_named_dtos;

/// A list route's answer, for the OpenAPI document.
macro_rules! resource_list_dto {
    (
        item: $item:ty,
        field: $field:ident,
        rename: $rename:literal,
        doc: $doc:literal,
        field_doc: $field_doc:literal
    ) => {
        #[doc = $doc]
        #[derive(Debug, Serialize, JsonSchema)]
        #[schemars(rename = $rename)]
        pub(crate) struct ListAnswer {
            /// The settings' revision (E-1.1), also in `ETag`.
            pub(crate) revision: String,
            #[doc = $field_doc]
            pub(crate) $field: Vec<$item>,
        }
    };
}
pub(crate) use resource_list_dto;

/// What a removal also takes out of the settings `doc` with the entry
/// `name` (as written): the names of what it took.
pub(crate) type AlsoRemoves = fn(&mut Map<String, Value>, &str) -> Vec<String>;

/// One kind of named entry.
#[derive(Debug)]
pub(crate) struct Kind {
    /// The settings' list (`alias`, `profile`).
    pub(crate) section: &'static str,
    /// What one entry is called in messages.
    pub(crate) what: &'static str,
    /// The same with its article (`an alias`).
    pub(crate) one: &'static str,
    /// The 404's code.
    pub(crate) not_found: &'static str,
    /// The 409's code.
    pub(crate) exists: &'static str,
    /// Whether names match with spaces trimmed and letter case ignored
    /// (else exactly).
    pub(crate) loose: bool,
    /// The lists whose entries' names a new entry may not take (409).
    pub(crate) taken: &'static [&'static str],
    /// Whether one entry is named by `?name=` (else by the path's
    /// `{name}`).
    pub(crate) by_query: bool,
    /// What else a removal takes out of the settings with the entry (its
    /// names), when anything.
    pub(crate) also_removes: Option<AlsoRemoves>,
}

/// Aliases (E-1.11, S-9.12).
pub(crate) const ALIAS: Kind = Kind {
    section: "alias",
    what: "alias",
    one: "an alias",
    not_found: "alias_not_found",
    exists: "alias_exists",
    loose: true,
    taken: &["alias"],
    by_query: false,
    also_removes: None,
};

/// Profiles (E-1.12, S-2.5).
pub(crate) const PROFILE: Kind = Kind {
    section: "profile",
    what: "profile",
    one: "a profile",
    not_found: "profile_not_found",
    exists: "profile_exists",
    loose: false,
    taken: &["profile"],
    by_query: false,
    also_removes: None,
};

/// How an entry differs from what runs (E-1.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "EntryPending")]
pub(crate) enum Pending {
    /// Not running yet: added once applied.
    Added,
    /// Running with other keys than it will have once applied.
    Changed,
    /// Running, and gone once applied.
    Removed,
}

/// One entry as the settings show it, with how it differs from what runs.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(rename = "NamedEntry")]
pub(crate) struct Item {
    /// The entry's keys: an alias's `name` and `model`, a profile's `name`
    /// and `models`.
    #[serde(flatten)]
    pub(crate) entry: Map<String, Value>,
    /// How it differs from what runs: added, changed, removed, or null
    /// when it runs as it is.
    pub(crate) pending: Option<Pending>,
}

impl Kind {
    /// Whether the name `given` names the entry named `written`; loose,
    /// only plain letters' case is ignored, as S-9.12's checks do.
    fn matches(&self, given: &str, written: &str) -> bool {
        if self.loose {
            given.trim().eq_ignore_ascii_case(written.trim())
        } else {
            given == written
        }
    }

    /// 404 for `name`.
    pub(crate) fn not_found(&self, name: &str) -> ApiError {
        ApiError::new(
            StatusCode::NOT_FOUND,
            ErrorType::InvalidRequest,
            self.not_found,
            format!("there is no {} named {name:?}", self.what),
        )
        .structured()
    }

    /// 409 for `name`, about the body's `name`.
    fn exists(&self, name: &str) -> ApiError {
        let message = format!("{name:?} is already the name of {}", self.one);
        ApiError::new(
            StatusCode::CONFLICT,
            ErrorType::InvalidRequest,
            self.exists,
            message.clone(),
        )
        .with_errors(about_name(message))
    }

    /// 422 `config_write_rejected` (the code of every failed check, S-2.7)
    /// when the settings hold the list as something other than a list of
    /// entries (a hand-written table): a write never replaces it, so it
    /// must be corrected by hand first (decision 418). About the request
    /// as a whole (pointer `""`): the problem is in the file.
    fn list_of(&self, doc: &Map<String, Value>) -> Result<(), ApiError> {
        match doc.get(self.section) {
            None | Some(Value::Array(_)) => Ok(()),
            Some(_) => Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorType::InvalidRequest,
                "config_write_rejected",
                format!(
                    "{section}: a list of entries, each written [[{section}]]; gateway.toml has something else there, so correct it by hand first",
                    section = self.section
                ),
            )
            .structured()),
        }
    }

    /// Where the entry `name` is in `doc`'s list.
    fn index_of(&self, doc: &Map<String, Value>, name: &str) -> Option<usize> {
        doc.get(self.section)?.as_array()?.iter().position(|entry| {
            entry
                .as_object()
                .and_then(name_of)
                .is_some_and(|written| self.matches(name, written))
        })
    }

    /// The entry `name` of `doc`, and where it is.
    fn entry_mut<'a>(
        &self,
        doc: &'a mut Map<String, Value>,
        name: &str,
    ) -> Result<(usize, &'a mut Value), ApiError> {
        self.list_of(doc)?;
        let at = self
            .index_of(doc, name)
            .ok_or_else(|| self.not_found(name))?;
        let entry = doc
            .get_mut(self.section)
            .and_then(Value::as_array_mut)
            .and_then(|list| list.get_mut(at))
            .ok_or_else(|| self.not_found(name))?;
        Ok((at, entry))
    }

    /// Refuses a `name` sent for the entry written `written` that is not
    /// its own (decision 417): `null_is_absent` for a `PUT`, where a null
    /// key is one left out.
    fn same_name(
        &self,
        sent: Option<&Value>,
        written: &str,
        null_is_absent: bool,
    ) -> Result<(), ApiError> {
        match sent {
            None => Ok(()),
            Some(Value::Null) if null_is_absent => Ok(()),
            Some(Value::String(given)) if self.matches(given, written) => Ok(()),
            Some(other) => Err(bad_name(format!(
                "the body names {other}, not the {what} {written:?} {named}: an entry cannot be renamed; add a new one and remove this one",
                what = self.what,
                named = if self.by_query {
                    "?name= names"
                } else {
                    "the path names"
                }
            ))),
        }
    }

    /// Whether an entry of one of the lists [`Kind::taken`] names is
    /// named `name`.
    fn is_taken(&self, doc: &Map<String, Value>, name: &str) -> bool {
        self.taken.iter().any(|list| {
            doc.get(*list)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_object)
                .filter_map(name_of)
                .any(|written| self.matches(name, written))
        })
    }
}

/// The one problem `message`, about the body's `name` (E-1.5).
fn about_name(message: String) -> Vec<ErrorItem> {
    vec![ErrorItem::new("/name".to_owned(), message, None)]
}

/// 400 `malformed_request` about the body's `name`.
fn bad_name(message: String) -> ApiError {
    ApiError::malformed(message.clone()).with_errors(about_name(message))
}

/// The entry's name, when it has one.
fn name_of(entry: &Map<String, Value>) -> Option<&str> {
    entry.get("name").and_then(Value::as_str)
}

/// The entries of `kind`'s list in `doc`.
fn entries<'a>(kind: &Kind, doc: &'a Map<String, Value>) -> Vec<&'a Map<String, Value>> {
    doc.get(kind.section)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect()
}

/// Adds the entry `sent` at the end of `kind`'s list in `doc` (`POST`).
/// Where it now is.
///
/// # Errors
///
/// 400 `malformed_request` when `sent` has no `name` text; 409 when an
/// entry of the list has it; 422 when the list is not a list.
pub(crate) fn add(
    kind: &Kind,
    doc: &mut Map<String, Value>,
    sent: Map<String, Value>,
) -> Result<usize, ApiError> {
    let Some(name) = sent.get("name").and_then(Value::as_str).map(str::to_owned) else {
        return Err(bad_name(format!(
            "the {} needs its name as text, in name",
            kind.what
        )));
    };
    kind.list_of(doc)?;
    if kind.is_taken(doc, &name) {
        return Err(kind.exists(&name));
    }
    let mut list = match doc.remove(kind.section) {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    list.push(Value::Object(sent));
    let at = list.len() - 1;
    doc.insert(kind.section.to_owned(), Value::Array(list));
    Ok(at)
}

/// Replaces the entry `name` of `doc` with `sent` (`PUT`), its name kept
/// as written. Where it is.
///
/// # Errors
///
/// 404; 400 `malformed_request` for another name; 422 when the list is
/// not a list.
pub(crate) fn replace(
    kind: &Kind,
    doc: &mut Map<String, Value>,
    name: &str,
    mut sent: Map<String, Value>,
) -> Result<usize, ApiError> {
    let (at, entry) = kind.entry_mut(doc, name)?;
    let written = entry
        .as_object()
        .and_then(name_of)
        .unwrap_or(name)
        .to_owned();
    kind.same_name(sent.get("name"), &written, true)?;
    sent.insert("name".to_owned(), json!(written));
    *entry = Value::Object(sent);
    Ok(at)
}

/// Merges `patch` into the entry `name` of `doc` (`PATCH`, RFC 7396).
/// Where it is.
///
/// # Errors
///
/// 404; 400 `malformed_request` for another name (null included); 422
/// when the list is not a list.
pub(crate) fn patch(
    kind: &Kind,
    doc: &mut Map<String, Value>,
    name: &str,
    patch: &Value,
) -> Result<usize, ApiError> {
    let (at, entry) = kind.entry_mut(doc, name)?;
    let written = entry
        .as_object()
        .and_then(name_of)
        .unwrap_or(name)
        .to_owned();
    kind.same_name(patch.get("name"), &written, false)?;
    merge_patch(entry, patch);
    // Its own name in another spelling is accepted, never written: a
    // patch does not rename.
    if let Some(entry) = entry.as_object_mut() {
        entry.insert("name".to_owned(), json!(written));
    }
    Ok(at)
}

/// Removes the entry `name` from `doc` (`DELETE`); a list left empty goes.
/// The entry's name as written.
///
/// # Errors
///
/// 404; 422 when the list is not a list.
pub(crate) fn remove(
    kind: &Kind,
    doc: &mut Map<String, Value>,
    name: &str,
) -> Result<String, ApiError> {
    let (at, entry) = kind.entry_mut(doc, name)?;
    let written = entry
        .as_object()
        .and_then(name_of)
        .unwrap_or(name)
        .to_owned();
    if let Some(list) = doc.get_mut(kind.section).and_then(Value::as_array_mut) {
        list.remove(at);
        if list.is_empty() {
            doc.remove(kind.section);
        }
    }
    Ok(written)
}

/// How the entry named `name` (as written) of the settings as they will
/// be differs from `ran`, the entries running, with the rows `rows` from
/// what runs to them (each entry labelled by its name as written).
fn pending_of(
    kind: &Kind,
    name: Option<&str>,
    ran: &[&Map<String, Value>],
    rows: &[Change],
) -> Option<Pending> {
    let name = name?;
    if !ran.iter().any(|entry| name_of(entry) == Some(name)) {
        return Some(Pending::Added);
    }
    rows.iter()
        .any(|row| {
            row.segments.len() > 2
                && row
                    .segments
                    .first()
                    .is_some_and(|piece| piece == kind.section)
                && row.segments.get(1).is_some_and(|piece| piece == name)
        })
        .then_some(Pending::Changed)
}

/// `kind`'s entries of `current` (the settings as they will be) in file
/// order, each with how it differs from `running` (the settings as they
/// run, both as `GET /admin/config` shows them), given the rows `rows`
/// from one to the other; then those only `running` has, as `removed`
/// (E-1.6).
pub(crate) fn listing(
    kind: &Kind,
    current: &Map<String, Value>,
    running: &Map<String, Value>,
    rows: &[Change],
) -> Vec<Item> {
    let (now, ran) = (entries(kind, current), entries(kind, running));
    let mut items: Vec<Item> = now
        .iter()
        .map(|entry| Item {
            entry: (*entry).clone(),
            pending: pending_of(kind, name_of(entry), &ran, rows),
        })
        .collect();
    let gone = ran.iter().filter(|entry| {
        let name = name_of(entry);
        name.is_some() && !now.iter().any(|kept| name_of(kept) == name)
    });
    items.extend(gone.map(|entry| Item {
        entry: (*entry).clone(),
        pending: Some(Pending::Removed),
    }));
    items
}

/// The entry `name`, as [`listing`] gives it, and as it runs (none when
/// it does not); an entry gone once applied can still be read. `None`
/// when neither has it.
pub(crate) fn one(
    kind: &Kind,
    current: &Map<String, Value>,
    running: &Map<String, Value>,
    rows: &[Change],
    name: &str,
) -> Option<(Item, Option<Map<String, Value>>)> {
    let named = |entry: &&&Map<String, Value>| {
        name_of(entry).is_some_and(|written| kind.matches(name, written))
    };
    let ran = entries(kind, running);
    let runs = ran.iter().find(named).map(|entry| (*entry).clone());
    let now = entries(kind, current);
    if let Some(entry) = now.iter().find(named) {
        let item = Item {
            entry: (*entry).clone(),
            pending: pending_of(kind, name_of(entry), &ran, rows),
        };
        return Some((item, runs));
    }
    let runs = runs?;
    let item = Item {
        entry: runs.clone(),
        pending: Some(Pending::Removed),
    };
    Some((item, Some(runs)))
}

#[cfg(test)]
#[path = "named-tests.rs"]
mod tests;
