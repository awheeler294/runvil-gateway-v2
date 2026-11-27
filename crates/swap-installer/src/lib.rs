//! The Windows swap installer (PLAN-SWAP-INSTALLER.md): puts the new Runvil
//! Gateway, carried at the end of the program's own file ([`payload`]), in
//! place of Workshop's own `runvil-gateway.exe` in an existing Runvil
//! install, keeping Workshop's as `runvil-gateway.exe.original`.
//!
//! [`run`] goes through the plan's steps in order: the file checks itself,
//! finds Runvil ([`find`]), looks at what is in place ([`swap`]), asks,
//! makes sure nothing runs from that folder ([`running`]), then puts the new
//! Gateway in, putting everything back on a failure. It never stops or
//! starts a program, never writes the registry, never deletes or overwrites
//! a backup (an older one is kept under a dated name), and never touches
//! the `.runvil` folder.
//!
//! Test builds (debug assertions on) first check every folder it could use
//! with the test safeguard ([`safeguard`]): each must be inside the
//! temporary folder, and never the real `%LOCALAPPDATA%\Runvil`.

use std::path::Path;

#[cfg(all(test, not(debug_assertions)))]
compile_error!("test builds need debug assertions on, so the test safeguard is compiled in");

pub mod cli;
pub mod find;
pub mod messages;
mod paths;
pub mod payload;
pub mod running;
#[cfg(debug_assertions)]
pub mod safeguard;
pub mod swap;

pub use find::Environment;
pub use messages::Outcome;

use find::Found;
use running::Use;
use swap::{InPlace, Stopped};

/// Puts the Gateway inside `installer` (the program's own file) into the
/// Runvil install `environment` leads to. `ask` gets each question and
/// answers yes (`true`) or no; a no changes nothing.
pub fn run(
    installer: &Path,
    environment: &Environment,
    ask: &mut dyn FnMut(&str) -> bool,
) -> Outcome {
    #[cfg(debug_assertions)]
    if let Err(reason) = safeguard::check(&environment.candidates(), &safeguard::System::current())
    {
        return Outcome::Refused { reason };
    }
    let Ok(payload) = payload::read(installer) else {
        return Outcome::Damaged;
    };
    let folder = match find::find(environment) {
        Found::At(folder) => folder,
        Found::NotFound => return Outcome::NotFound,
        Found::NeedsAdmin(folder) => return Outcome::NeedsAdmin { folder },
        Found::NotRunvil(folder) => return Outcome::NotRunvilFolder { folder },
    };
    let state = match swap::read_state(&folder, &payload) {
        Ok(state) => state,
        Err(error) => {
            return Outcome::Failed {
                detail: format!(
                    "the Gateway in {} cannot be read ({error}). Nothing was changed.",
                    folder.display()
                ),
            };
        }
    };
    if state.gateway == (InPlace::Ours { same_build: true }) {
        return Outcome::AlreadyInPlace { folder };
    }
    let question = messages::put_in_question(&folder);
    if !ask(&question) {
        return Outcome::NotConfirmed { question };
    }
    if let Some(busy) = busy(running::check_folder(&folder)) {
        return busy;
    }
    if matches!(state.gateway, InPlace::Ours { .. }) && !state.backup {
        let warning = messages::no_backup_warning(&folder);
        if !ask(&warning) {
            return Outcome::NotConfirmed { question: warning };
        }
    }
    let stamp = swap::stamp(time::OffsetDateTime::now_utc());
    match swap::put_in(&folder, &payload, state, &stamp) {
        Ok(kept_older) => Outcome::Done { kept_older },
        Err(Stopped::Changed) => Outcome::ChangedMeanwhile { folder },
        Err(Stopped::Busy(found)) => busy(found).unwrap_or(Outcome::StillRunning),
        Err(Stopped::Failed(detail)) => Outcome::Failed { detail },
    }
}

/// The outcome when the Gateway or Workshop is not free to change.
fn busy(found: Use) -> Option<Outcome> {
    match found {
        Use::Free => None,
        Use::Running => Some(Outcome::StillRunning),
        Use::CannotCheck { file, error } => Some(Outcome::CannotCheck { file, error }),
    }
}
