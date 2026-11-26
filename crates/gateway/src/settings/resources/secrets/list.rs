//! The list of every secret (E-1.14): each one's state as it will be
//! once applied, who uses it, whether it can be changed here and how it
//! differs from what runs. Split from `secrets.rs` to keep it under 500
//! lines.

use toml::{Table, Value as Toml};

use super::{Name, SecretView, endpoints, state_in};
use crate::settings::resources::named::Pending;
use crate::settings::stage::review::rows::Change;
use crate::settings::store::{OWN_KEY, Saved};
use crate::settings::view::secrets::{Status, hint};

/// What the list is worked out from.
pub(crate) struct Sides<'a> {
    /// The settings as they will be once applied: the file and its keys.
    pub(crate) staged: (&'a Table, &'a Saved),
    /// The settings that run: the file as written and the saved keys.
    pub(crate) running: (&'a Table, &'a Saved),
    /// The Gateway's own key in effect (S-2.15).
    pub(crate) own_key: &'a str,
    /// Whether `HF_TOKEN` decides the token (S-17.8).
    pub(crate) hf_decided: bool,
    /// The environment.
    pub(crate) var: &'a dyn Fn(&str) -> Option<String>,
}

/// Every secret (E-1.14), in the spec's order, the connections in the
/// staged file's order and then those it removes; `rows` the review's
/// rows (S-2.8), which say what changes.
pub(crate) fn listed(sides: &Sides<'_>, rows: &[Change]) -> Vec<SecretView> {
    let (staged, staged_keys) = sides.staged;
    let (running, running_keys) = sides.running;
    let about = |path: &str| rows.iter().any(|row| row.path == path);
    let view = |name: &Name, used_by: Vec<String>, changeable: bool, removed: bool| {
        let after = state_in(staged, staged_keys, name, sides.var);
        let before = state_in(running, running_keys, name, sides.var);
        let mut changed = about(&name.text());
        if let Name::Endpoint(id) = name {
            changed |= about(&format!("endpoint.{id}"));
        }
        let pending = if removed {
            Some(Pending::Removed)
        } else {
            pending_of(changed, before.status, after.status)
        };
        SecretView {
            name: name.text(),
            status: after.status,
            hint: after.hint,
            variable: after.variable,
            used_by,
            changeable,
            pending,
        }
    };
    // The Gateway's own key as in effect: the file's value, else the one
    // the Gateway made (S-2.15); it changes only at the next start.
    let own = state_in(running, &Saved::default(), &Name::Own, sides.var);
    let mut list = vec![SecretView {
        name: OWN_KEY.to_owned(),
        status: Status::Set,
        hint: match own.status {
            Status::Missing => hint(Some(sides.own_key)),
            _ => own.hint,
        },
        variable: own.variable,
        used_by: vec!["server".to_owned()],
        changeable: false,
        pending: None,
    }];
    let staged_ids = endpoint_ids(staged);
    for id in &staged_ids {
        let name = Name::Endpoint(id.clone());
        list.push(view(&name, models_of(staged, id), true, false));
    }
    for id in endpoint_ids(running) {
        if !staged_ids.contains(&id) {
            let used_by = models_of(running, &id);
            list.push(view(&Name::Endpoint(id), used_by, false, true));
        }
    }
    let search = vec!["web_search".to_owned()];
    list.push(view(&Name::WebSearch, search, true, false));
    let hf = vec!["hf".to_owned()];
    list.push(view(&Name::HfToken, hf, !sides.hf_decided, false));
    list
}

/// The ids of the `[[endpoint]]` entries of `table`, in order.
fn endpoint_ids(table: &Table) -> Vec<String> {
    endpoints(table)
        .into_iter()
        .filter_map(|entry| entry.get("id").and_then(Toml::as_str))
        .map(str::to_owned)
        .collect()
}

/// The models of `table` whose first connection is `id` (S-16.2: the
/// first serves every request), of every kind.
fn models_of(table: &Table, id: &str) -> Vec<String> {
    table
        .get("model")
        .and_then(Toml::as_array)
        .into_iter()
        .flatten()
        .filter_map(Toml::as_table)
        .filter(|model| {
            model
                .get("endpoints")
                .and_then(Toml::as_array)
                .and_then(|list| list.first())
                .and_then(Toml::as_str)
                == Some(id)
        })
        .filter_map(|model| model.get("name").and_then(Toml::as_str))
        .map(str::to_owned)
        .collect()
}

/// How a secret differs from what runs (E-1.6): only when a review row is
/// about it (`changed`), by whether it has a value before and after.
fn pending_of(changed: bool, running: Status, staged: Status) -> Option<Pending> {
    if !changed {
        return None;
    }
    match (running != Status::Missing, staged != Status::Missing) {
        (false, true) => Some(Pending::Added),
        (true, false) => Some(Pending::Removed),
        (true, true) => Some(Pending::Changed),
        (false, false) => None,
    }
}
