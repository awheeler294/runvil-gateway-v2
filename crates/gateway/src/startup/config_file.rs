//! Which settings file the Gateway uses (C-12.1): the first of `--config
//! <PATH>`; the `RUNVIL_GATEWAY_CONFIG` environment variable when it names
//! an existing file; `gateway.toml` beside the executable; `gateway.toml` in
//! the working folder; `<home>/.runvil/gateway.toml`. When none exists, the
//! first-run file is written at the last of these.
//!
//! A file named with `--config` is used even when it is missing, so the
//! start stops with the reason rather than quietly reading another file
//! (OVERNIGHT-DECISIONS.md 81). [`read_settings`] reads it and writes the
//! first-run files.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::StartError;
use super::places::Places;
use super::registry::{self, Registry};
use crate::log::Secrets;
use crate::settings;
use crate::settings::profiles::Selection;

/// The settings file's name everywhere but `--config` and the variable.
pub(crate) const FILE_NAME: &str = "gateway.toml";

/// The variable that may name the settings file (C-12.1).
pub(crate) const VARIABLE: &str = "RUNVIL_GATEWAY_CONFIG";

/// How the settings file was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    /// `--config <PATH>`.
    CommandLine,
    /// The `RUNVIL_GATEWAY_CONFIG` variable.
    Variable,
    /// `gateway.toml` beside the executable.
    BesideProgram,
    /// `gateway.toml` in the working folder.
    WorkingFolder,
    /// `<home>/.runvil/gateway.toml`, existing or to be written on first run.
    StateFolder,
}

/// The settings file chosen, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    /// The file.
    pub(crate) path: PathBuf,
    /// How it was found.
    pub(crate) how: How,
}

/// Where to look, as the environment gives it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Candidates {
    /// `--config`'s value.
    pub(crate) command_line: Option<PathBuf>,
    /// `RUNVIL_GATEWAY_CONFIG`'s value (empty counts as not set).
    pub(crate) variable: Option<OsString>,
    /// The folder holding the executable.
    pub(crate) program_dir: Option<PathBuf>,
    /// The working folder.
    pub(crate) working_dir: Option<PathBuf>,
    /// `<home>/.runvil/gateway.toml`.
    pub(crate) default: PathBuf,
}

impl Candidates {
    /// Where to look, given `--config`'s value, the environment read
    /// through `var`, and the default file `default`.
    pub(crate) fn from_env(
        command_line: Option<PathBuf>,
        var: impl Fn(&str) -> Option<OsString>,
        default: PathBuf,
    ) -> Self {
        Self {
            command_line,
            variable: var(VARIABLE),
            program_dir: std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf)),
            working_dir: std::env::current_dir().ok(),
            default,
        }
    }

    /// Chooses the file as the module says; `is_file` says whether a path
    /// names an existing file.
    pub(crate) fn choose(&self, is_file: impl Fn(&Path) -> bool) -> Chosen {
        self.found(is_file)
            .unwrap_or_else(|| chosen(self.default.clone(), How::StateFolder))
    }

    /// The file chosen before the default one: `--config`'s, or the first
    /// existing file of the others; `None` when only the default is left.
    pub(crate) fn found(&self, is_file: impl Fn(&Path) -> bool) -> Option<Chosen> {
        if let Some(path) = &self.command_line {
            return Some(chosen(path.clone(), How::CommandLine));
        }
        let variable = self
            .variable
            .as_ref()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let found = [
            (variable, How::Variable),
            (
                self.program_dir.as_ref().map(|dir| dir.join(FILE_NAME)),
                How::BesideProgram,
            ),
            (
                self.working_dir.as_ref().map(|dir| dir.join(FILE_NAME)),
                How::WorkingFolder,
            ),
        ]
        .into_iter()
        .find_map(|(path, how)| path.filter(|path| is_file(path)).map(|path| (path, how)));
        found.map(|(path, how)| chosen(path, how))
    }
}

fn chosen(path: PathBuf, how: How) -> Chosen {
    Chosen { path, how }
}

/// Reads the settings file (writing the first-run files when it is the
/// default one and missing, C-12.1), with the problems of the `.env` file
/// beside it (S-2.3; `main` loaded its variables already) and the keys
/// saved from the Settings page (S-2.13; a warning for each that must be
/// entered again, S-2.14), uses the Gateway's own key when the file has
/// none (S-2.15), hides every key from the log (S-3.15), logs each key
/// accepted with no effect (S-2.5), and gives
/// the places with the folders the settings place (S-2.16), which test
/// builds check first (R-41). The first-run file holds the speech models
/// unless the installer declined them, read from `registry` only then
/// (C-3.11).
pub(crate) fn read_settings(
    places: &Places,
    secrets: &Secrets,
    registry: &dyn Registry,
    pid: u32,
) -> Result<(settings::Settings, Places), StartError> {
    let path = &places.settings_file;
    let is_default = *path == places.state_dir.join(FILE_NAME);
    tracing::info!("using the settings file {}", path.display());
    let dot_env = settings::dot_env::read(&settings::dot_env::beside(path));
    // The saved keys (S-2.13), hidden from the log as soon as read (S-3.15);
    // those that must be entered again are named (S-2.14).
    let store = settings::store::Store::new(places.secrets_file(), places.key_file());
    let saved = store.read();
    saved.hide(secrets);
    for warning in saved.warnings() {
        tracing::warn!("{warning}");
    }
    let (mut settings, created) = settings::load_or_create(
        path,
        &Places::first_run_temp(path, pid),
        is_default,
        &dot_env.problems,
        &|| first_run_speech(registry),
        &mut || settings::own_key(&store, &saved),
    )?;
    settings.saved = saved;
    secrets.hide(settings.api_key.as_str());
    for note in &settings.notes {
        tracing::info!("{note}");
    }
    if created {
        tracing::info!("wrote the first-run settings file {}", path.display());
        first_run_state(places, pid);
    }
    let settings_folder = path.parent().unwrap_or_else(|| Path::new(""));
    let places = places
        .clone()
        .with_folders(&settings.folders.placed(&places.home, settings_folder))
        .with_template_files(settings.template_files());
    #[cfg(debug_assertions)]
    super::safeguard::System::current()
        .and_then(|system| super::safeguard::check(&places.all(), &system))
        .map_err(|refusal| StartError::Safeguard(refusal.to_string()))?;
    overlaps(&places, path)?;
    Ok((settings, places))
}

/// S-2.20: the program's own folders and the Hugging Face cache must not
/// overlap, a problem of the settings file `path` (S-2.4).
fn overlaps(places: &Places, path: &Path) -> Result<(), settings::SettingsError> {
    let problems = places.overlaps(&|name| std::env::var_os(name));
    if problems.is_empty() {
        Ok(())
    } else {
        Err(settings::SettingsError::Invalid {
            path: path.to_path_buf(),
            problems,
        })
    }
}

/// The places with the folders the settings file places (S-2.16), for a
/// run that does not serve (the install command, S-1.6): the file is read
/// but never written, so a missing default file means the default folders
/// and no first-run file. Test builds check the places (R-41). The reason
/// when the file cannot be read or is refused.
pub(crate) fn places_without_serving(places: &Places) -> Result<Places, String> {
    let path = &places.settings_file;
    let is_default = *path == places.state_dir.join(FILE_NAME);
    let with_folders = if is_default && !path.exists() {
        places.clone()
    } else {
        let dot_env = settings::dot_env::read(&settings::dot_env::beside(path));
        let temp = Places::first_run_temp(path, std::process::id());
        // Nothing is written: a file with no key gets one that is never
        // saved, as this run does not serve.
        let (settings, _) = settings::load_or_create(
            path,
            &temp,
            false,
            &dot_env.problems,
            &|| settings::Speech::Included,
            &mut settings::unsaved_key,
        )
        .map_err(|error| error.to_string())?;
        let settings_folder = path.parent().unwrap_or_else(|| Path::new(""));
        places
            .clone()
            .with_folders(&settings.folders.placed(&places.home, settings_folder))
    };
    #[cfg(debug_assertions)]
    super::safeguard::System::current()
        .and_then(|system| super::safeguard::check(&with_folders.all(), &system))
        .map_err(|refusal| refusal.to_string())?;
    overlaps(&with_folders, path).map_err(|error| error.to_string())?;
    Ok(with_folders)
}

/// Chooses the profile (C-12.2, S-1.2; S-1.1 step 4): `flag`
/// (`--profile`), then `RUNVIL_PROFILE`, then the saved selection beside
/// the settings file, read only when neither is given. Logs which, and any
/// warning; a flag or variable naming no defined profile is the start's
/// failure.
pub(crate) fn choose_profile(
    settings: &settings::Settings,
    places: &Places,
    flag: Option<&str>,
) -> Result<Option<String>, String> {
    use settings::profiles::{self, VARIABLE};
    let state_file = places.state_file();
    let variable = std::env::var(VARIABLE).ok().filter(|name| !name.is_empty());
    let typed = flag
        .map(|_| "--profile")
        .or_else(|| variable.as_ref().map(|_| VARIABLE));
    let saved = if typed.is_some() {
        profiles::Saved::Absent
    } else {
        profiles::read_saved(&state_file)
    };
    let choice = profiles::choose(
        &settings.profiles,
        flag,
        variable.as_deref(),
        saved,
        &state_file,
    )?;
    if let Some(warning) = &choice.warning {
        tracing::warn!("{warning}");
    }
    match (&choice.profile, typed) {
        (Some(name), Some(from)) => tracing::info!("profile \"{name}\" (from {from})"),
        (Some(name), None) => tracing::info!("profile \"{name}\" (from {})", state_file.display()),
        (None, _) => tracing::info!("no profile: no model loads at start"),
    }
    Ok(choice.profile)
}

/// The profile chosen at start ([`choose_profile`]) as the routes keep it
/// (C-7.1 to C-7.3), and the local models it loads at start (S-1.2).
pub(crate) fn selection(
    settings: &settings::Settings,
    places: &Places,
    flag: Option<&str>,
) -> Result<(Arc<Selection>, Vec<String>), StartError> {
    let running = choose_profile(settings, places, flag).map_err(StartError::Profile)?;
    let start_up_models = settings.start_up_models(running.as_deref());
    let state_file = places.state_file();
    let selection = Selection::new(&settings.profiles, running, state_file);
    Ok((Arc::new(selection), start_up_models))
}

/// The installer's speech choice for the first-run file (C-3.11), logged.
fn first_run_speech(registry: &dyn Registry) -> settings::Speech {
    let speech = registry::installer_speech(registry);
    if speech == settings::Speech::Declined {
        tracing::info!(
            "the installer declined speech ({} = 0): the first-run file has no speech models",
            registry::INSTALL_STT
        );
    }
    speech
}

/// Writes the first-run profile selection, `default`, beside the first-run
/// settings file (C-12.1, C-12.2), never replacing one that is there. A
/// failure is only logged: an absent file means "no profile".
fn first_run_state(places: &Places, pid: u32) {
    let path = places.state_file();
    let text = settings::first_run_state_text();
    match settings::create_new(&path, &Places::first_run_temp(&path, pid), text.as_bytes()) {
        Ok(true) => tracing::info!("wrote the first-run profile selection {}", path.display()),
        Ok(false) => {}
        Err(error) => tracing::warn!("cannot write {}: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    use super::{Candidates, How};

    fn candidates() -> Candidates {
        Candidates {
            command_line: None,
            variable: Some(OsString::from("var.toml")),
            program_dir: Some(PathBuf::from("exe")),
            working_dir: Some(PathBuf::from("cwd")),
            default: PathBuf::from("home/.runvil/gateway.toml"),
        }
    }

    #[test]
    fn c12_1_the_first_existing_file_is_used_in_the_contracts_order() {
        let all = |_: &Path| true;
        let chosen = candidates().choose(all);
        assert_eq!(
            (chosen.path, chosen.how),
            (PathBuf::from("var.toml"), How::Variable)
        );
        let not_var = |path: &Path| path != Path::new("var.toml");
        let chosen = candidates().choose(not_var);
        assert_eq!(chosen.path, Path::new("exe").join("gateway.toml"));
        assert_eq!(chosen.how, How::BesideProgram);
        let only_cwd = |path: &Path| path.starts_with("cwd");
        let chosen = candidates().choose(only_cwd);
        assert_eq!(chosen.path, Path::new("cwd").join("gateway.toml"));
        assert_eq!(chosen.how, How::WorkingFolder);
        let chosen = candidates().choose(|_| false);
        assert_eq!(chosen.path, PathBuf::from("home/.runvil/gateway.toml"));
        assert_eq!(chosen.how, How::StateFolder);
    }

    #[test]
    fn c12_1_config_on_the_command_line_wins_even_when_missing() {
        let mut given = candidates();
        given.command_line = Some(PathBuf::from("mine.toml"));
        let chosen = given.choose(|_| false);
        assert_eq!(
            (chosen.path, chosen.how),
            (PathBuf::from("mine.toml"), How::CommandLine)
        );
    }

    #[test]
    fn c12_1_an_empty_variable_counts_as_not_set() {
        let mut given = candidates();
        given.variable = Some(OsString::new());
        let chosen = given.choose(|path: &Path| path.as_os_str().is_empty());
        assert_eq!(chosen.how, How::StateFolder);
    }
}
