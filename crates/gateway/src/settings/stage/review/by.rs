//! Who staged each change of the staged edit (E-1.15), shaped as the change
//! log's `by` (E-1.19): `page` for the sign-in cookie, `gateway_key` for the
//! Gateway's own key, `named_key` with its name for a named key (S-3.16;
//! agents come with E-3). A named key's id and scope are kept too, never
//! answered: a `stage` key may revert only its own changes (E-3.6) and
//! send no key (E-3.5).
//!
//! A staged edit keeps [`Who`] in its record, beside the digests that pair
//! it with its keys (`gateway.toml.next.base`, decision 386): the caller who
//! first staged it, then each path a later staging write changed, with
//! that write's caller (a named key's name, id and scope as `by_name`,
//! `by_key` and `by_scope`). A change is credited to the newest later write that
//! touched its path, else to the first; a record written before this build
//! has none, and its rows say null.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::rows;
use crate::http::key::KeyName;
use crate::http::registry::{Credential, Scope};
use crate::settings::profiles::toml_string;

/// Who staged a change (E-1.15), as the change log's `by` (E-1.19).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "StagedBy")]
pub(crate) struct By {
    /// `page` for the sign-in cookie, `gateway_key` for the Gateway's own
    /// key (which Workshop's panel also uses).
    pub(crate) kind: Kind,
    /// A named key's name; null for the page and the Gateway's own key.
    pub(crate) name: Option<String>,
    /// How the change came: `admin_api`.
    pub(crate) via: Via,
    /// A named key's id and scope; never answered.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) key: Option<KeyRef>,
}

/// A named key, as who staged a change keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyRef {
    /// Its id (S-3.16).
    pub(crate) id: String,
    /// Its scope (E-1.17).
    pub(crate) scope: Scope,
}

/// Who a caller is (E-1.19's `kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "StagedByKind")]
pub(crate) enum Kind {
    /// The sign-in cookie.
    Page,
    /// The Gateway's own key.
    GatewayKey,
    /// A named key (S-3.16).
    NamedKey,
}

/// How a change came (E-1.19's `via`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "StagedVia")]
pub(crate) enum Via {
    /// The admin routes.
    AdminApi,
}

impl Kind {
    /// Its name, as answered and recorded.
    fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::GatewayKey => "gateway_key",
            Self::NamedKey => "named_key",
        }
    }

    /// The kind named `text`.
    fn named(text: &str) -> Option<Self> {
        [Self::Page, Self::GatewayKey, Self::NamedKey]
            .into_iter()
            .find(|kind| kind.name() == text)
    }
}

impl By {
    /// A caller of this kind, through the admin routes.
    pub(crate) fn kind(kind: Kind) -> Self {
        Self {
            kind,
            name: None,
            via: Via::AdminApi,
            key: None,
        }
    }

    /// The caller of a request with the `extensions` the gate gave it: the
    /// page for the sign-in cookie, a named key with its name, id and
    /// scope, else the Gateway's own key.
    pub(crate) fn of(extensions: &axum::http::Extensions) -> Self {
        match extensions.get::<Credential>() {
            Some(Credential::Cookie) => Self::kind(Kind::Page),
            Some(Credential::NamedKey(id, scope)) => Self {
                kind: Kind::NamedKey,
                name: Some(
                    extensions
                        .get::<KeyName>()
                        .map_or_else(String::new, |KeyName(name)| name.clone()),
                ),
                via: Via::AdminApi,
                key: Some(KeyRef {
                    id: id.as_str().to_owned(),
                    scope: *scope,
                }),
            },
            _ => Self::kind(Kind::GatewayKey),
        }
    }

    /// Whether this caller may send key text (E-3.5): all but a named key
    /// whose scope is below `admin`.
    pub(crate) fn may_send_keys(&self) -> bool {
        self.key
            .as_ref()
            .is_none_or(|key| key.scope == Scope::Admin)
    }

    /// Whether this caller may revert only its own changes (E-3.6): a
    /// named key whose scope is below `admin`.
    pub(crate) fn reverts_only_its_own(&self) -> bool {
        !self.may_send_keys()
    }

    /// Whether `other` is the same named key as this one (by its id).
    pub(crate) fn same_key(&self, other: &Self) -> bool {
        matches!((&self.key, &other.key), (Some(mine), Some(theirs)) if mine.id == theirs.id)
    }

    /// Its lines in a record (`by`, and a named key's `by_name`,
    /// `by_key` and `by_scope`).
    fn record(&self) -> String {
        let mut lines = format!("by = {}\n", toml_string(self.kind.name()));
        if let Some(key) = &self.key {
            let name = self.name.as_deref().unwrap_or_default();
            lines.push_str("by_name = ");
            lines.push_str(&toml_string(name));
            lines.push_str("\nby_key = ");
            lines.push_str(&toml_string(&key.id));
            lines.push_str("\nby_scope = ");
            lines.push_str(&toml_string(key.scope.name()));
            lines.push('\n');
        }
        lines
    }

    /// The caller a record's `table` keeps; `None` when it keeps none
    /// (or a named key without its id or scope).
    fn from_record(table: &toml::Table) -> Option<Self> {
        let text = |name: &str| table.get(name).and_then(toml::Value::as_str);
        let kind = Kind::named(text("by")?)?;
        if kind != Kind::NamedKey {
            return Some(Self::kind(kind));
        }
        let scope = [Scope::Read, Scope::Stage, Scope::Admin]
            .into_iter()
            .find(|scope| Some(scope.name()) == text("by_scope"))?;
        Some(Self {
            kind,
            name: Some(text("by_name").unwrap_or_default().to_owned()),
            via: Via::AdminApi,
            key: Some(KeyRef {
                id: text("by_key")?.to_owned(),
                scope,
            }),
        })
    }
}

/// Who staged what in one staged edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Who {
    /// The caller who first staged it; `None` when its record was written
    /// before this build, which kept no one.
    pub(crate) first: Option<By>,
    /// Each path a later staging write changed, piece by piece (an entry's
    /// label one piece), with its caller, oldest first.
    pub(crate) later: Vec<(Vec<String>, By)>,
}

impl Who {
    /// A staged edit first staged by `caller`.
    pub(crate) fn new(caller: &By) -> Self {
        Self {
            first: Some(caller.clone()),
            later: Vec::new(),
        }
    }

    /// A staged edit whose record keeps no one (written before this
    /// build): its changes are credited to no one until a write changes
    /// them.
    pub(crate) fn unknown() -> Self {
        Self {
            first: None,
            later: Vec::new(),
        }
    }

    /// After a staging write by `caller` that changed the paths `changed`:
    /// each takes the caller, and an earlier entry for the same path or a
    /// path inside it is dropped (the newer one covers it).
    pub(crate) fn after(&self, changed: &[Vec<String>], caller: &By) -> Self {
        let mut later: Vec<(Vec<String>, By)> = self
            .later
            .iter()
            .filter(|(path, _)| !changed.iter().any(|new| inside(path, new)))
            .cloned()
            .collect();
        later.extend(changed.iter().map(|path| (path.clone(), caller.clone())));
        Self {
            first: self.first.clone(),
            later,
        }
    }

    /// Who staged the change at `path` (piece by piece): the newest later
    /// write that changed it, a part of it or something it is in, else the
    /// first; `None` when no one is known.
    pub(crate) fn of(&self, path: &[String]) -> Option<By> {
        self.later
            .iter()
            .rev()
            .find(|(changed, _)| inside(changed, path) || inside(path, changed))
            .map_or_else(|| self.first.clone(), |(_, by)| Some(by.clone()))
    }

    /// Its lines in the record, after its pair's own: `by` for the first
    /// (none when unknown), then an `[[edit.later]]` for each later change,
    /// its path a list of pieces.
    pub(crate) fn record(&self) -> String {
        let mut lines = self.first.as_ref().map_or_else(String::new, By::record);
        for (path, by) in &self.later {
            let pieces: Vec<String> = path.iter().map(|piece| toml_string(piece)).collect();
            lines.push_str("[[edit.later]]\npath = [");
            lines.push_str(&pieces.join(", "));
            lines.push_str("]\n");
            lines.push_str(&by.record());
        }
        lines
    }

    /// The one in the record's `[[edit]]` `table`; `None` when it keeps no
    /// one (a record written before this build) or cannot be read.
    pub(crate) fn from_record(table: &toml::Table) -> Option<Self> {
        let kind = By::from_record;
        let first = kind(table);
        let later = table
            .get("later")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .map(|item| {
                let item = item.as_table()?;
                let path = item
                    .get("path")?
                    .as_array()?
                    .iter()
                    .map(|piece| piece.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()?;
                Some((path, kind(item)?))
            })
            .collect::<Option<Vec<_>>>()?;
        (first.is_some() || !later.is_empty()).then_some(Self { first, later })
    }
}

/// Whether `path` is `of` or inside it, piece by piece: (`local_model`,
/// `llama-3.1-8b`, `context`) is inside (`local_model`, `llama-3.1-8b`),
/// not inside (`local_model`, `llama-3`).
fn inside(path: &[String], of: &[String]) -> bool {
    path.starts_with(of)
}

/// The paths a staging write changes, from the staged edit `before` to
/// `after`, both shown with the saved keys' marks.
pub(crate) fn changed(before: &Map<String, Value>, after: &Map<String, Value>) -> Vec<Vec<String>> {
    let settings = BTreeMap::new();
    let context = rows::Context {
        settings: &settings,
        running_profile: None,
    };
    rows::changes(before, after, &context)
        .into_iter()
        .map(|row| row.segments)
        .collect()
}

#[cfg(test)]
#[path = "by-tests.rs"]
mod tests;
