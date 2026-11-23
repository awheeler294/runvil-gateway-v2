//! S-2.9 step 4: the applied changes take effect as each one's `applies`
//! says (part 26f). The settings in effect are replaced ([`Live::apply`]);
//! then, at once:
//!
//! - the library's `[[local_model]]` entries: a new entry can be loaded,
//!   a changed one loads with its new settings next time, and meanwhile a
//!   running model whose load settings changed shows `reload_required`
//!   (S-10.7); a running model's `default_temperature` is listed at once;
//! - the load time limits (next load) and the chat limits and largest
//!   request body (next request);
//! - the log level, unless `RUST_LOG` decides (E-1.23);
//! - the defined profiles, so one an apply added can be switched to
//!   (C-7.3); the running profile's models wait for the next start;
//! - `GET /admin/config`'s values in effect (S-2.6).
//!
//! A removed entry's model is unloaded once it answers nothing, its load
//! cancelled (S-10.27, S-10.9; [`crate::llama::loads::Loads::unload_removed`]).
//! What waits for the next start is listed in [`crate::settings::live`].

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::http::Gate;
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

/// Takes `applied` into effect in `gate`'s services, `live` holding the
/// settings in effect. The names of the `[[local_model]]` entries the apply
/// removed, for [`crate::llama::loads::Loads::unload_removed`].
pub(crate) fn take_effect(gate: &Gate, live: &Live, applied: Settings) -> Vec<String> {
    let (before, after) = live.apply(applied);
    gate.library.set_local_models(after.local_models.clone());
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
    gate.chat.set_limits(crate::chat::Limits::from_seconds(
        after.keepalive_seconds,
        after.first_token_seconds,
        after.stream_stall_seconds,
    ));
    gate.request_limit
        .store(after.request_limit, Ordering::Relaxed);
    gate.profiles.set_defined(&after.profiles);
    gate.log_level.set(after.log_level);
    gate.view.applied(&after);
    removed
}

#[cfg(test)]
#[path = "effects-tests.rs"]
mod tests;
