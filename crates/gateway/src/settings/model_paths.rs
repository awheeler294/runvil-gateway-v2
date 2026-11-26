//! The chat template file a `[[local_model]]` entry names,
//! `chat_template_file` (S-11.19), judged before any file call (S-2.18,
//! S-2.19).
//!
//! The file is the model server's to read: the Gateway passes the path as
//! written, a leading `~` read as the home folder ([`template_path`],
//! D-143; `--chat-template-file`, [`crate::llama::options`]), and never
//! reads, writes or deletes it. Blank means not set. A value starting
//! `builtin:` (the existing Gateway's bundled templates) is accepted with no
//! effect, and a note says so once for the model in the log at start-up
//! (S-2.5).
//!
//! At start-up, a path naming another computer or a device (a mapped
//! network drive counts, by Windows' own table of drives) or lying inside
//! another app's private folder is a problem of S-2.4, judged from its text
//! (`model "<name>": chat_template_file (<path>) ...`,
//! OVERNIGHT-DECISIONS.md 334). Before each load it is judged again
//! ([`refused_now`]), since drives come and go: a drive letter with no
//! device now (a network drive not connected, which opening would make
//! Windows reconnect) is never handed to the model server, and every link
//! on the way is judged before anything follows it, all with a leading `~`
//! read as the home folder, which start-up does not know
//! ([`crate::library::disk::links`]). Test builds list each file for the
//! test safeguard ([`Settings::template_files`], R-41.3).

use std::path::{Path, PathBuf};

use super::Settings;
use super::model::{LocalModel, Written};
use super::{is_network_path, network_path_problem, protected};

/// The start of the existing Gateway's names for its bundled templates.
const BUILTIN: &str = "builtin:";

/// What an entry's `chat_template_file` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplateFile<'a> {
    /// Left out, blank, or not text (a problem of S-2.4 already).
    NotSet,
    /// A `builtin:` name: accepted, with no effect.
    Builtin,
    /// A path, exactly as written.
    Path(&'a str),
}

impl LocalModel {
    /// The entry's `chat_template_file` (S-11.19).
    pub(crate) fn template_file(&self) -> TemplateFile<'_> {
        match &self.chat_template_file {
            Some(Written::Text(text)) if text.trim().is_empty() => TemplateFile::NotSet,
            Some(Written::Text(text)) if text.trim_start().starts_with(BUILTIN) => {
                TemplateFile::Builtin
            }
            Some(Written::Text(text)) => TemplateFile::Path(text),
            Some(Written::NotText) | None => TemplateFile::NotSet,
        }
    }
}

impl Settings {
    /// The template files the entries name, each as the model server is
    /// given it ([`template_path`]; it reads a relative one from the
    /// working folder), for the test safeguard (R-41.3).
    pub(crate) fn template_files(&self, home: &Path) -> Vec<PathBuf> {
        self.local_models
            .iter()
            .filter_map(|model| match model.template_file() {
                TemplateFile::Path(path) => Some(template_path(path, home)),
                TemplateFile::NotSet | TemplateFile::Builtin => None,
            })
            .collect()
    }
}

/// The template file written `path` as the model server is given it
/// (S-11.19, DECISIONS.md D-143): exactly as written, except that a leading
/// `~` (alone, or before a `/` or `\`) is the home folder `home`.
pub(crate) fn template_path(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    }
}

/// The forms of `path` judged from its text at start-up: exactly as
/// written, and without surrounding spaces, as S-2.18 reads a path. A
/// refusal of either refuses it.
fn judged(path: &str) -> impl Iterator<Item = &Path> {
    let trimmed = path.trim();
    std::iter::once(Path::new(path)).chain((trimmed != path).then(|| Path::new(trimmed)))
}

/// The forms of `path` judged before a load, a leading `~` read as `home`
/// ([`template_path`]): as the model server is given it, and without
/// surrounding spaces, as S-2.18 reads a path. A refusal of either refuses
/// it.
fn judged_at(path: &str, home: &Path) -> Vec<PathBuf> {
    let given = template_path(path, home);
    let trimmed = template_path(path.trim(), home);
    if trimmed == given {
        vec![given]
    } else {
        vec![given, trimmed]
    }
}

/// How the problems of model `name` name the setting.
fn setting(name: &str) -> String {
    format!("model \"{name}\": chat_template_file")
}

/// The refusal of the template file `path` of model `name` from its text
/// alone (S-2.18, S-2.19), if any.
fn refused_by_text(name: &str, path: &str) -> Option<String> {
    if is_network_path(path) {
        Some(network_path_problem(&setting(name), Path::new(path)))
    } else if judged(path).any(protected::is_private) {
        Some(protected::private_problem(&setting(name), path))
    } else {
        None
    }
}

/// Adds S-2.4's problems of the entries `models`' template files, and
/// S-2.5's note for each `builtin:` one; `kept` gives where each of
/// `models` was in the list as sent.
pub(super) fn check(
    models: &[LocalModel],
    kept: &super::problem::Kept,
    problems: &mut super::problem::Problems,
    notes: &mut Vec<String>,
) {
    for (index, model) in models.iter().enumerate() {
        match model.template_file() {
            TemplateFile::NotSet => {}
            TemplateFile::Builtin => notes.push(format!(
                "local_model \"{}\".chat_template_file is accepted but has no effect in this Gateway",
                model.name
            )),
            TemplateFile::Path(path) => {
                if let Some(problem) = refused_by_text(&model.name, path) {
                    let at = kept.item("local_model", index);
                    problems.at(at.then("chat_template_file"), problem);
                }
            }
        }
    }
}

/// Why a load of `model` may not hand its template file to the model server
/// now, if it names one: its text names another computer or a device (a
/// drive mapped since start-up included) or another app's private folder; its
/// drive letter has no device now; or a link on the way may not be followed
/// (the private-folder refusal, as OVERNIGHT-DECISIONS.md 276 and 300).
/// Its text is judged as at start-up, then each form of the path with a
/// leading `~` read as `home` ([`judged_at`]). Every part of the path, the
/// file's own name last, is looked at with `symlink_metadata` only, so a
/// file that is itself a link is caught too; nothing is opened, read or
/// written.
pub(crate) fn refused_now(model: &LocalModel, home: &Path) -> Option<String> {
    let TemplateFile::Path(path) = model.template_file() else {
        return None;
    };
    let name = &model.name;
    if let Some(refusal) = refused_by_text(name, path) {
        return Some(refusal);
    }
    let forms = judged_at(path, home);
    if forms
        .iter()
        .any(|form| is_network_path(&form.to_string_lossy()))
    {
        return Some(network_path_problem(&setting(name), Path::new(path)));
    }
    if forms.iter().any(|form| protected::is_private(form)) {
        return Some(protected::private_problem(&setting(name), path));
    }
    if forms
        .iter()
        .any(|form| crate::library::browse::drives::without_device(form))
    {
        return Some(format!("{} ({path}): Path does not exist", setting(name)));
    }
    if !forms
        .iter()
        .all(|form| crate::library::disk::links::followable(form))
    {
        return Some(protected::private_problem(&setting(name), path));
    }
    None
}

#[cfg(test)]
#[path = "model_paths-tests.rs"]
mod tests;
