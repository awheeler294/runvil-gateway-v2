//! The checks of a staged edit that look across the whole staged file:
//! S-2.20's overlaps of the folders it places, and no `"***"` written as a
//! key (S-2.7). Split from `stage.rs` to keep it under 500 lines.

use std::path::Path;

use toml::Table;

use super::Place;
use crate::settings::problem::{Place as Spot, Problem, Problems};
use crate::settings::view::config;
use crate::settings::view::secrets::STARS;
use crate::settings::{Folders, expand};

/// S-2.20's problems of the folders the staged file `staged` places, its
/// references resolved through `var`, each at the folder setting involved.
pub(super) fn overlaps(
    place: &Place<'_>,
    staged: &Table,
    var: &dyn Fn(&str) -> Option<String>,
) -> Vec<Problem> {
    let mut resolved = staged.clone();
    expand::expand(&mut resolved, var, &mut Problems::default());
    let section = |name: &str| resolved.get(name).and_then(toml::Value::as_table);
    let text = |name: &str, key: &str| {
        section(name)
            .and_then(|table| table.get(key))
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    let scan_dirs = section("local").and_then(|local| local.get("scan_dirs"));
    let folders = Folders::checked(
        text("local", "cache_dir"),
        text("local", "model_storage_dir"),
        text("hf", "cache_dir"),
        scan_dirs,
        &mut Problems::default(),
    );
    let folder = place
        .settings_file
        .parent()
        .unwrap_or_else(|| Path::new(""));
    let placed = folders.placed(&place.places.home, folder);
    place
        .places
        .clone()
        .with_folders(&placed)
        .overlapping(place.var_os)
        .into_iter()
        .map(|(key, problem)| {
            // The folder setting involved that the document gives: the
            // `[local]` one, else the cache (E-1.5).
            let written = |name: &str, key: &str| {
                staged
                    .get(name)
                    .and_then(toml::Value::as_table)
                    .is_some_and(|table| table.contains_key(key))
            };
            let at = if written("local", key) {
                Spot::key(&["local", key])
            } else if written("hf", "cache_dir") {
                Spot::key(&["hf", "cache_dir"])
            } else {
                Spot::whole()
            };
            Problem::at(at, problem)
        })
        .collect()
}

/// A problem for each key in the staged file `staged` written as `"***"`,
/// which stands for a key and is never one (S-2.7): it would otherwise be
/// sent to a provider as the key. The values of `headers` and `env` are
/// keys too (OVERNIGHT-DECISIONS.md 397).
pub(crate) fn star_keys(staged: &Table) -> Problems {
    let mut found = Problems::default();
    stars_in(staged, ("", &Spot::whole(), false), &mut found);
    found
}

/// [`star_keys`] for `table`, at `path` (named so in messages) and
/// `spot`; every value in it is a key when `all`.
fn stars_in(table: &Table, (path, spot, all): (&str, &Spot, bool), found: &mut Problems) {
    for (key, value) in table {
        let here = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        let at = spot.clone().then(key);
        match value {
            toml::Value::String(text)
                if text == STARS && (all || matches!(key.as_str(), "api_key" | "token")) =>
            {
                found.at(at, format!(
                    "{here}: \"***\" stands for a key and is never written as one; send the key itself, or \"***\" only where a key is kept"
                ));
            }
            toml::Value::Table(inner) => {
                stars_in(inner, (&here, &at, config::holds_keys(key)), found);
            }
            toml::Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    if let Some(inner) = item.as_table() {
                        let named = config::label(
                            inner.get("id").and_then(toml::Value::as_str),
                            inner.get("name").and_then(toml::Value::as_str),
                            index,
                        );
                        let entry = format!("{here}.{named}");
                        stars_in(inner, (&entry, &at.clone().at(index), false), found);
                    }
                }
            }
            _ => {}
        }
    }
}
