//! S-2.9 step 4: the applied changes take effect as each one's `applies`
//! says (part 26f). The settings in effect are replaced ([`Live::apply`]);
//! then, at once:
//!
//! - the library's `[[local_model]]` entries: a new entry can be loaded,
//!   a changed one loads with its new settings next time, and meanwhile a
//!   running model whose load settings changed shows `reload_required`
//!   (S-10.7); a running model's `default_temperature` is listed at once;
//! - the load time limits and `[local] pin_in_memory` and `reserve_ram`
//!   (next load, S-11.10), the other `[local]` loading keys
//!   ([`crate::settings::Loading`]), and the chat limits and largest request body
//!   (next request);
//! - the log level, unless `RUST_LOG` decides (E-1.23);
//! - whether the request monitor records, from the next request (S-2.21);
//! - the speed lines' interval, at once (S-2.23, S-21.25);
//! - the Gateway's own Hugging Face token (S-2.2's order: the file, then
//!   `HF_TOKEN`, then the saved token), hidden from the log and used from
//!   the next request to Hugging Face (S-2.25);
//! - the connections and online models, with their keys (S-16, S-2.13),
//!   hidden from the log and used from the next request;
//! - the web search's settings and its key (S-23.8, S-2.13), the key hidden
//!   from the log, read from the settings in effect at each search;
//! - the defined profiles, so one an apply added can be switched to
//!   (C-7.3); the running profile's models wait for the next start;
//! - the scan folders (S-19.15): the library takes the new `[local]
//!   scan_dirs` folders, the `--scan-dir` ones kept; the apply route then
//!   has it look at the disk at once ([`Effects::scan_changed`]);
//! - the embedding model and its device (S-15.37): a helper that no longer
//!   matches is taken off the model list and unloaded, even mid-reply, and
//!   a configured entry of the helper's name takes its place;
//! - the public address, stopped when turned off (S-3.21; turning it on
//!   starts it in step 2, `apply/routes.rs`);
//! - `GET /admin/config`'s values in effect (S-2.6).
//!
//! A removed entry's model is unloaded once it answers nothing, its load
//! cancelled (S-10.27, S-10.9; [`crate::llama::loads::Loads::unload_removed`]).
//! What waits for the next start is listed in [`crate::settings::live`].

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::http::Gate;
use crate::llama::helper::Names;
use crate::log::Secrets;
use crate::settings::Settings;
use crate::settings::live::{Live, waits_for_start};
use crate::settings::stage::review::rows::Change;

/// `reloaded` and `restart_required` for the applied `changes` (S-2.9):
/// any change taken into the settings in effect (at once, or from the
/// next request, load or download: OVERNIGHT-DECISIONS.md, 13.6), and any
/// that waits for the next start.
pub(crate) fn answer(changes: &[Change]) -> (bool, bool) {
    (
        changes.iter().any(|change| !waits_for_start(change)),
        changes.iter().any(waits_for_start),
    )
}

/// The Gateway's own Hugging Face token once `after` is in effect (S-2.2,
/// S-2.25): `[hf] token` from the settings file, else `HF_TOKEN` (read
/// through `var`), else the token saved from the Settings page.
pub(crate) fn own_hf_token(
    after: &Settings,
    var: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let variable = var("HF_TOKEN");
    crate::settings::store::hf_token(after.hf_token.as_deref(), variable.as_deref(), &after.saved)
}

/// What the apply route starts once the changes are in effect.
#[derive(Debug, Default)]
pub(crate) struct Effects {
    /// The names of the `[[local_model]]` entries the apply removed, for
    /// [`crate::llama::loads::Loads::unload_removed`].
    pub(crate) removed: Vec<String>,
    /// Whether the scan folders changed, for
    /// [`crate::library::Library::follow_scan_change`].
    pub(crate) scan_changed: bool,
    /// The embedding helper this apply took off the model list, for
    /// [`crate::llama::loads::Loads::unload_replaced_helper`] (S-15.37).
    pub(crate) helper: Option<String>,
}

/// Takes `applied` into effect in `gate`'s services, `live` holding the
/// settings in effect; a new Hugging Face token is added to `secrets`, so
/// the log never shows it.
pub(crate) fn take_effect(
    gate: &Gate,
    live: &Live,
    applied: Settings,
    secrets: &Secrets,
) -> Effects {
    let (before, after) = live.apply(applied);
    let token = own_hf_token(&after, &|name| std::env::var(name).ok());
    if let Some(token) = &token {
        secrets.hide(token);
    }
    gate.hf.own_token().set(token);
    for key in after.provider_keys() {
        secrets.hide(key);
    }
    gate.chat.providers.set(after.online.clone());
    gate.chat.search.set(after.web_search.clone());
    gate.library.set_local_models(after.local_models.clone());
    // Aliases take effect at apply (S-2.26, S-9.12).
    gate.library.set_aliases(after.aliases.clone());
    for model in &after.local_models {
        gate.models.know(&model.name);
        gate.models.refresh_listing(&model.name, model);
    }
    let removed: Vec<String> = before
        .local_models
        .iter()
        .map(|model| model.name.clone())
        .filter(|name| !after.local_models.iter().any(|model| model.name == *name))
        .collect();
    // No new request finds a removed entry's model (S-10.27).
    for name in &removed {
        gate.models.removing(name);
    }
    gate.loads.set_load_limits(
        Duration::from_secs(after.load_stall_seconds),
        Duration::from_secs(after.load_max_seconds),
    );
    gate.loads.set_hold(after.hold);
    gate.loads.set_loading(after.loading);
    // A helper that no longer matches the embedding model or its device
    // is taken off the list, and unloaded by the apply route (S-15.37).
    gate.loads
        .set_embedding_model(after.embedding_model.clone());
    let helper = gate.loads.apply_embedding(
        Names::of(before.embedding_model.as_deref()) != Names::of(after.embedding_model.as_deref())
            || before.loading.embedding_device != after.loading.embedding_device,
        &after.local_models,
    );
    gate.chat.set_limits(crate::chat::Limits::from_seconds(
        after.keepalive_seconds,
        after.first_token_seconds,
        after.stream_stall_seconds,
    ));
    gate.request_limit
        .store(after.request_limit, Ordering::Relaxed);
    gate.allowed_sites.set(&after.cors_origins);
    // Turned off, the public address stops (S-3.21); turned on, it
    // started in step 2.
    if !after.public_tunnel {
        gate.tunnel.stop();
    }
    gate.profiles.set_defined(&after.profiles);
    gate.log_level.set(after.log_level);
    gate.monitor.set_enabled(after.request_monitor);
    gate.speed.set(after.stats_interval_seconds);
    gate.sheets.set_file_address(after.cloud_models_url.clone());
    let scan_changed = (before.folders.scan_dirs != after.folders.scan_dirs
        || before.folders.scan_subfolders != after.folders.scan_subfolders)
        && set_scan_dirs(gate, &after);
    gate.view.applied(&after, &gate.library.scan_dirs());
    Effects {
        removed,
        scan_changed,
        helper,
    }
}

/// Gives the library the `[local] scan_dirs` folders of `after`, placed
/// as at start-up (`~` the home folder, a relative folder read from the
/// settings file's folder); whether its scan folders changed.
fn set_scan_dirs(gate: &Gate, after: &Settings) -> bool {
    let Some(staging) = gate.view.staging() else {
        // Unreachable: an apply runs only with staging set up.
        tracing::warn!("the scan folders were not changed: staging is not set up");
        return false;
    };
    let base = gate
        .view
        .settings_file()
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""));
    let placed = after.folders.placed(&staging.places.home, base).scan_dirs;
    let folders = &after.folders;
    gate.library
        .set_file_scan_dirs(crate::library::disk::scan_live::in_file(
            &folders.scan_dirs,
            &folders.scan_subfolders,
            &placed,
        ))
}

#[cfg(test)]
#[path = "effects-tests.rs"]
mod tests;
