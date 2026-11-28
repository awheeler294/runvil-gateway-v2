//! The refusals S-2.7 makes before the checks, in its order after
//! `active_profile`: a change to a setting only a hand edit changes
//! (S-2.11, and a model's `env`, S-11.24), compared with `gateway.toml` as
//! it is on disk now; a value for `[hf] cache_dir` while an environment
//! variable decides it (S-2.17); new key text for `[hf] token` while
//! `HF_TOKEN` decides it (S-2.2); a change to `[server] log_level` while
//! `RUST_LOG` decides it (E-1.23). And an edit that turns the public
//! address on ([`turns_tunnel_on`]): from anyone while it is locked
//! (decision 621), else from any caller but the Settings page with its
//! sign-in cookie (S-3.21).

use std::path::Path;

use serde_json::{Map, Value};
use toml::Table;

use super::review::by::{By, Kind};
use super::{DOCUMENT, Place as Staging, Refusal, SET_BY_ENVIRONMENT_HINT};
use crate::settings::model_edits;
use crate::settings::problem::Place;
use crate::settings::problem::{Problem, Problems, Refused};
use crate::settings::view::config;
use crate::settings::view::entries::SETTINGS;
use crate::settings::view::hf_cache;

/// The value at `name` (`<section>.<key>`, with the section's own dots) in
/// `object`.
pub(super) fn at<'a>(object: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    let mut parts = name.split('.');
    let mut value = object.get(parts.next()?)?;
    for part in parts {
        value = value.as_object()?.get(part)?;
    }
    Some(value).filter(|value| !value.is_null())
}

/// The settings `sent` (the document sent) changes that only a hand edit
/// may change, each with where it is (E-1.5): those of S-2.11 compared with
/// `disk` as `GET /admin/config` shows it, then each model's `env` the
/// staged file `staged` adds, changes or removes (S-11.24).
pub(crate) fn hand_edits(
    sent: &Map<String, Value>,
    disk: &Table,
    staged: &Table,
) -> Vec<(String, Place)> {
    let shown = config::object(disk, &|text| text.to_owned());
    let mut names: Vec<(String, Place)> = SETTINGS
        .iter()
        .filter(|setting| setting.hand_edit)
        .filter(|setting| at(sent, setting.name) != at(&shown, setting.name))
        .map(|setting| (setting.name.to_owned(), Place::setting(setting.name)))
        .collect();
    names.extend(
        model_edits::env_changes(staged, disk)
            .into_iter()
            .map(|(index, name)| {
                let place = Place::item("local_model", index).then("env");
                (format!("local_model.{name}.env"), place)
            }),
    );
    names
}

/// The text written at `[hf] <key>` in `table`, when it is text.
fn hf_text<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get("hf")?.as_table()?.get(key)?.as_str()
}

/// The variable that decides `[hf] cache_dir` when the document `sent`
/// gives it a value while `disk` leaves it out (blank counts as left out):
/// `HF_HUB_CACHE` or `HF_HOME`, read through `var`. Sending it blank, as
/// `GET /admin/config` shows a blank one, is not a value.
pub(crate) fn cache_set_by(
    sent: &Map<String, Value>,
    disk: &Table,
    var: &dyn Fn(&str) -> Option<String>,
) -> Option<&'static str> {
    let in_file = hf_text(disk, "cache_dir").is_some_and(|text| !text.trim().is_empty());
    let given = at(sent, "hf.cache_dir")
        .is_some_and(|value| value.as_str().is_none_or(|text| !text.trim().is_empty()));
    if in_file || !given {
        return None;
    }
    hf_cache::set_by(false, var)
}

/// Whether `sent` (the document sent) changes `[server] log_level` from
/// `disk` while `RUST_LOG` (read through `var_os`, as it is) is there and
/// decides it (E-1.23); the value on disk sent back is no change.
pub(crate) fn log_level_set_by(
    sent: &Map<String, Value>,
    disk: &Table,
    var_os: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> bool {
    let decides = crate::log::set_by_environment(var_os("RUST_LOG").as_deref());
    let shown = config::object(disk, &|text| text.to_owned());
    decides && at(sent, LOG_LEVEL) != at(&shown, LOG_LEVEL)
}

/// Whether `sent` changes `[server] cloud_models_url` from `disk` while
/// `RUNVIL_MODELS_SHEET_URL` (read through `var_os`) decides it (E-1.23).
pub(crate) fn sheet_address_set_by(
    sent: &Map<String, Value>,
    disk: &Table,
    var_os: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> bool {
    let decides =
        crate::download::sheet::decided(var_os(crate::download::sheet::VARIABLE)).is_some();
    let shown = config::object(disk, &|text| text.to_owned());
    decides && at(sent, SHEET_ADDRESS) != at(&shown, SHEET_ADDRESS)
}

/// The cloud model sheet's address setting (E-1.23).
pub(crate) const SHEET_ADDRESS: &str = "server.cloud_models_url";

/// The log level's setting (E-1.23).
pub(crate) const LOG_LEVEL: &str = "server.log_level";

/// Whether `HF_TOKEN` (read through `var`) decides the Hugging Face token:
/// it is set and `disk` gives no token (none, blank, or a reference with
/// no value; S-2.2).
pub(crate) fn token_set_by(disk: &Table, var: &dyn Fn(&str) -> Option<String>) -> bool {
    let in_file = hf_text(disk, "token")
        .and_then(|text| crate::settings::expand::resolve(text, var).ok())
        .is_some_and(|token| !token.trim().is_empty());
    !in_file && var("HF_TOKEN").is_some_and(|token| !token.trim().is_empty())
}

/// The 422 `set_by_environment` with `message`, pointing at `at`.
pub(super) fn one(at: Place, message: String) -> Refusal {
    let mut problems = Problems::default();
    problems.add(Problem::at(at, message.clone()).hinted(SET_BY_ENVIRONMENT_HINT));
    Refusal::SetByEnvironment(Refused {
        message,
        errors: problems.listed(Some(DOCUMENT)),
    })
}

/// S-2.7's refusals of a change to a setting an environment variable
/// decides: `[hf] cache_dir`, the log level and the cloud model sheet's
/// address (E-1.23).
pub(super) fn set_by_environment(
    sent: &Map<String, Value>,
    disk: &Table,
    place: &Staging<'_>,
) -> Option<Refusal> {
    if let Some(name) = cache_set_by(sent, disk, place.var) {
        return Some(one(
            Place::key(&["hf", "cache_dir"]),
            format!("The Hugging Face cache location is set by the environment variable {name}."),
        ));
    }
    if log_level_set_by(sent, disk, place.var_os) {
        let message = "The log level is set by the environment variable RUST_LOG.";
        return Some(one(
            Place::key(&["server", "log_level"]),
            message.to_owned(),
        ));
    }
    if sheet_address_set_by(sent, disk, place.var_os) {
        let message = "The cloud model sheet's address is set by the environment variable RUNVIL_MODELS_SHEET_URL.";
        return Some(one(
            Place::key(&["server", "cloud_models_url"]),
            message.to_owned(),
        ));
    }
    None
}

/// Whether staging `after` turns the public address on (S-3.21):
/// `[server] public_tunnel` is true in it and was not in `before`, the
/// staged edit so far, else the settings file on disk (a hand edit is the
/// owner's own).
pub(super) fn turns_tunnel_on(before: &Table, after: &Table) -> bool {
    let on = |table: &Table| {
        table
            .get("server")
            .and_then(|server| server.get("public_tunnel"))
            .and_then(toml::Value::as_bool)
            == Some(true)
    };
    on(after) && !on(before)
}

/// Whether `caller` may stage an edit that turns the public address on:
/// nobody while it is locked (decision 621, [`tunnel_locked`]), then only
/// the owner with the sign-in cookie (S-3.21).
pub(super) fn may_turn_tunnel_on(caller: &By, place: &Staging<'_>) -> Result<(), Refusal> {
    if crate::tunnel::locked::is_locked(place.var_os) {
        return Err(Refusal::Rejected(tunnel_locked(
            place.settings_file,
            Some(DOCUMENT),
        )));
    }
    if caller.kind != Kind::Page {
        return Err(Refusal::SignInRequired);
    }
    Ok(())
}

/// The 422 `config_write_rejected` refusal of turning the public address
/// on while it is locked (decision 621), for the settings file at `path`,
/// pointing at `server.public_tunnel` in the document at `document` (E-1.5;
/// `None`: the settings file itself, as an apply says).
pub(crate) fn tunnel_locked(path: &Path, document: Option<&str>) -> Refused {
    let mut problems = Problems::default();
    let at = Place::key(&["server", "public_tunnel"]);
    problems
        .add(Problem::at(at, crate::tunnel::locked::MESSAGE).hinted(crate::tunnel::locked::HINT));
    let errors = problems.listed(document);
    let message = crate::settings::SettingsError::Invalid {
        path: path.to_path_buf(),
        problems,
    };
    Refused {
        message: message.to_string(),
        errors,
    }
}

#[cfg(test)]
#[path = "tunnel_on-tests.rs"]
mod tunnel_on_tests;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{cache_set_by, hand_edits, token_set_by};

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    fn object(value: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn s2_11_s11_24_hand_edit_settings_compared_with_the_disk() {
        let disk = table(
            "[server]\nbind = \"127.0.0.1:0\"\napi_key = \"secret-key\"\n\
             [[local_model]]\nname = \"m\"\nsource = \"a\"\nenv = { A = \"1\" }\n",
        );
        // Left as on disk (the key as `GET /admin/config` shows it).
        let same = object(&json!({"server": {"bind": "127.0.0.1:0", "api_key": "***"}}));
        assert!(hand_edits(&same, &disk, &disk).is_empty());
        let changed = object(&json!({"server": {"bind": "0.0.0.0:1", "api_key": "other",
            "trust_loopback": false}, "hf": {"base_url": "https://x.example"}}));
        let staged = table("[[local_model]]\nname = \"m\"\nsource = \"a\"\n");
        let names: Vec<String> = hand_edits(&changed, &disk, &staged)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            [
                "server.bind",
                "server.api_key",
                "server.trust_loopback",
                "hf.base_url",
                "local_model.m.env"
            ]
        );
    }

    #[test]
    fn s2_17_s2_2_a_variable_decides_only_while_the_file_leaves_it_out() {
        let var = |name: &str| (name == "HF_HOME" || name == "HF_TOKEN").then(|| "x".to_owned());
        let none = |_: &str| None;
        let empty = table("[hf]\ncache_dir = \"\"\n");
        let sent = object(&json!({"hf": {"cache_dir": "C:/cache"}}));
        assert_eq!(cache_set_by(&sent, &empty, &var), Some("HF_HOME"));
        assert_eq!(cache_set_by(&sent, &empty, &none), None);
        let blank = object(&json!({"hf": {"cache_dir": ""}}));
        assert_eq!(cache_set_by(&blank, &empty, &var), None);
        let written = table("[hf]\ncache_dir = \"C:/hub\"\n");
        assert_eq!(cache_set_by(&sent, &written, &var), None);
        assert!(token_set_by(&empty, &var));
        assert!(token_set_by(&table("[hf]\ntoken = \"${NONE}\"\n"), &var));
        assert!(!token_set_by(&table("[hf]\ntoken = \"t\"\n"), &var));
        assert!(!token_set_by(&empty, &none));
    }
}
