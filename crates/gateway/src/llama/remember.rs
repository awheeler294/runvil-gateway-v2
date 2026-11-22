//! Remembering the chosen build (S-13.19) and old records (S-13.20).
//!
//! An install that names a backend, or `auto`, installs and records it.
//! One that names none (the command without `--backend`) uses the
//! remembered choice: the record's `backend_choice`, or, in an old record
//! without one, the `backend` it records (S-13.20). A remembered `auto`
//! means the automatic choice. When this computer or the release has no
//! build for a remembered backend, the automatic choice is installed
//! instead, the command says so, and the record keeps the choice with
//! `backend_choice_unavailable: true`, so a later install tries it again.

use super::choose::{self, AUTO, Choice, Platform};
use super::github::Release;
use super::pick::{self, Picked};
use super::record::{BACKENDS, Record};
use crate::system::hardware::Hardware;

/// What an install installs and records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decided {
    /// The backend tried first.
    pub(crate) choice: Choice,
    /// For a remembered backend: the automatic choice, installed when the
    /// release has no build for it.
    pub(crate) fallback: Option<Choice>,
    /// What the record keeps as `backend_choice`.
    pub(crate) backend_choice: String,
    /// Why the remembered backend cannot be used on this computer, when it
    /// cannot (`choice` is then the automatic choice).
    pub(crate) unavailable: Option<String>,
}

/// What to install (S-13.6, S-13.19): `asked` (`--backend`), else the
/// choice `record` remembers, else the automatic choice.
pub(crate) fn decide(
    asked: Option<&str>,
    record: Option<&Record>,
    hardware: &Hardware,
    platform: Platform,
) -> Result<Decided, String> {
    if let Some(asked) = asked {
        return Ok(Decided {
            choice: choose::choose(Some(asked), None, hardware, platform)?,
            fallback: None,
            backend_choice: asked.to_owned(),
            unavailable: None,
        });
    }
    let automatic = choose::automatic(hardware, platform);
    let remembered = record.map(|record| {
        record
            .backend_choice
            .clone()
            .unwrap_or_else(|| record.backend.clone())
    });
    let Some(remembered) = remembered.filter(|choice| choice != AUTO) else {
        return Ok(Decided {
            choice: automatic,
            fallback: None,
            backend_choice: AUTO.to_owned(),
            unavailable: None,
        });
    };
    if !BACKENDS.contains(&remembered.as_str()) {
        return Err(choose::unsupported(&remembered));
    }
    Ok(
        match choose::choose(None, Some(&remembered), hardware, platform) {
            Ok(choice) => Decided {
                choice,
                fallback: Some(automatic),
                backend_choice: remembered,
                unavailable: None,
            },
            Err(why) => Decided {
                choice: automatic,
                fallback: None,
                backend_choice: remembered,
                unavailable: Some(why),
            },
        },
    )
}

/// The build of `release` for `decided` (S-13.7), and whether the record
/// marks the remembered choice unavailable: when the release has no build
/// for a remembered backend, the automatic choice's build, with the
/// reason and S-13.19's line logged.
pub(crate) fn pick<'a>(
    release: &'a Release,
    decided: &Decided,
    hardware: &Hardware,
    platform: Platform,
) -> Result<(Picked<'a>, bool), String> {
    match pick::pick(release, decided.choice, hardware, platform) {
        Ok(picked) => Ok((picked, decided.unavailable.is_some())),
        Err(reason) => {
            let Some(automatic) = decided.fallback else {
                return Err(reason);
            };
            tracing::info!("{reason}");
            tracing::info!("{}", unavailable_text(&decided.backend_choice));
            Ok((pick::pick(release, automatic, hardware, platform)?, true))
        }
    }
}

/// S-13.19's line when the remembered `backend` has no build here.
pub(crate) fn unavailable_text(backend: &str) -> String {
    format!(
        "the {backend} backend chosen earlier isn't available here; installing the automatic choice"
    )
}

#[cfg(test)]
#[path = "remember-tests.rs"]
mod tests;
