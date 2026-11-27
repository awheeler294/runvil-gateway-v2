//! The test safeguard, compiled only into builds with debug assertions
//! (every `cargo build`, `cargo test` and `cargo nextest run` build, never
//! `cargo build --release`): before anything is looked at, every folder
//! the installer could use must be inside the computer's temporary folder,
//! and is never the real `%LOCALAPPDATA%\Runvil`. The real local app-data
//! folder is asked from Windows itself, never from a variable a test could
//! change. Places are judged from their text alone, so a real folder is
//! never looked at on disk.

use std::path::{Path, PathBuf};

use crate::find::DEFAULT_FOLDER;
use crate::paths::inside;

/// The words every refusal line starts with.
pub const MESSAGE_START: &str = "test safeguard";

/// What places are judged against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    /// The computer's temporary folder.
    pub temp_dir: PathBuf,
    /// The real local app-data folder, as Windows reports it.
    pub real_local_app_data: Option<PathBuf>,
}

impl System {
    /// This computer's.
    #[must_use]
    pub fn current() -> Self {
        Self {
            temp_dir: std::env::temp_dir(),
            real_local_app_data: dirs::data_local_dir(),
        }
    }
}

/// Checks every place at once.
///
/// # Errors
///
/// The refusal, one line per place that is the real Runvil folder or is not
/// inside the temporary folder.
pub fn check(places: &[PathBuf], system: &System) -> Result<(), String> {
    let real_runvil = system
        .real_local_app_data
        .as_ref()
        .map(|folder| folder.join(DEFAULT_FOLDER));
    let lines: Vec<String> = places
        .iter()
        .filter_map(|place| judge(place, real_runvil.as_deref(), &system.temp_dir))
        .map(|line| format!("{MESSAGE_START}: {line}"))
        .collect();
    if lines.is_empty() {
        Ok(())
    } else {
        Err(lines.join("\n"))
    }
}

/// Why `place` is refused, if it is.
fn judge(place: &Path, real_runvil: Option<&Path>, temp_dir: &Path) -> Option<String> {
    if let Some(real) = real_runvil
        && (inside(place, real) || inside(real, place))
    {
        return Some(format!(
            "{} is (or holds) the real Runvil folder {}; tests use stand-in folders only",
            place.display(),
            real.display()
        ));
    }
    (!inside(place, temp_dir)).then(|| {
        format!(
            "{} is not inside the temporary folder {}",
            place.display(),
            temp_dir.display()
        )
    })
}
