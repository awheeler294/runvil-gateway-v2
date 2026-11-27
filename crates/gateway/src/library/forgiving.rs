//! Forgiving names (S-9.13, S-9.14): step 5 of S-9.10, for requests with
//! the key or the sign-in cookie on the routes that take them (S-9.11).
//!
//! A name is compared, trimmed, in any letter case and with `\` read as
//! `/`, with the keys of the local models in the library (never online
//! models), held in memory: nothing is read from disk (decision 505). A
//! model's own keys are its name, its file's full path and its file's name
//! without `.gguf`; a repo's keys (`org/repo`, `repo`) make a group of every
//! model of that repo; a folder of the models folder holding a model's file
//! makes a group with its keys (its full path, its name, and
//! `<parent>/<name>` when the parent is not the models folder). Scan folders
//! are not built yet. A group answers with its preferred member (S-9.14),
//! or the member whose label is the quant asked for after the last `:`.

use std::path::Path;
use std::sync::PoisonError;

use super::Library;
use super::hide::is_location;
use super::known::{self, Known, file_title};
use crate::download::label::{file_label, looks_like_quant, preferred};
use crate::settings::LocalModel;

/// A library model's keys (S-9.13) and label (S-9.14); keys are compared
/// text ([`compared`]).
#[derive(Debug, Clone)]
pub(crate) struct Keyed {
    /// Its own name, as written.
    name: String,
    /// Its own keys: its name, its file's full path, its file's name
    /// without `.gguf`.
    own: Vec<String>,
    /// Its repo, `org/repo`.
    repo: Option<String>,
    /// The folder of the models folder holding its file: its full path and
    /// its keys.
    folder: Option<(String, Vec<String>)>,
    /// Its label, as written.
    label: String,
}

/// "Quant missing" (S-9.13): the name before the last `:`, trimmed, the
/// quant as given, trimmed, and the group's labels in the library's order,
/// without repeats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Missing {
    pub(crate) model: String,
    pub(crate) quant: String,
    pub(crate) available: Vec<String>,
}

impl Missing {
    /// Its 404's message (S-9.13).
    pub(crate) fn message(&self) -> String {
        format!(
            "The model '{}' is downloaded, but the quant '{}' is not. Available quants: {}.",
            self.model,
            self.quant,
            self.available.join(", ")
        )
    }
}

/// What a forgiving name reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Forgiven {
    /// The local model of that name.
    Model(String),
    /// A group's quant that is not on the computer.
    QuantMissing(Missing),
    /// Nothing.
    Nothing,
}

/// `text` as keys are compared: trimmed, `\` read as `/`, in lower case.
fn compared(text: &str) -> String {
    text.trim().replace('\\', "/").to_lowercase()
}

/// The repo of a file inside a Hugging Face cache folder,
/// `.../models--<org>--<repo>/snapshots/...` (`--` read as `/`), compared.
fn cache_repo(file: &str) -> Option<String> {
    let file = compared(file);
    let parts: Vec<&str> = file.split('/').collect();
    parts.windows(2).find_map(|pair| match pair {
        [first, "snapshots"] => first
            .strip_prefix("models--")
            .map(|rest| rest.replace("--", "/")),
        _ => None,
    })
}

/// The folder holding `file` when it is inside the models folder
/// `models_dir` (compared) but not directly in it: its full path and keys.
fn folder(file: &str, models_dir: &str) -> Option<(String, Vec<String>)> {
    let file = compared(file);
    let (folder, _) = file.rsplit_once('/')?;
    folder.strip_prefix(models_dir)?.strip_prefix('/')?;
    let (parent, name) = folder.rsplit_once('/')?;
    let mut keys = vec![folder.to_owned(), name.to_owned()];
    if parent != models_dir {
        let parent_name = parent.rsplit('/').next().unwrap_or(parent);
        keys.push(format!("{parent_name}/{name}"));
    }
    Some((folder.to_owned(), keys))
}

impl Keyed {
    /// `known`'s keys and label; `source` is its entry's, for a
    /// `[[local_model]]`; `models_dir` is the models folder, compared.
    fn new(known: &Known, source: Option<&str>, models_dir: &str) -> Self {
        let path_shaped =
            |source: &&str| is_location(source) || source.to_ascii_lowercase().ends_with(".gguf");
        let file = known
            .files
            .as_ref()
            .and_then(|files| files.first())
            .map(|file| file.to_string_lossy().into_owned())
            .or_else(|| source.filter(path_shaped).map(str::to_owned));
        let mut own = vec![compared(&known.name)];
        if let Some(file) = &file {
            own.push(compared(file));
            own.push(compared(&file_title(file)));
        }
        let repo = known
            .repo
            .as_deref()
            .map(|repo| compared(repo.rsplit_once(':').map_or(repo, |(repo, _)| repo)))
            .or_else(|| file.as_deref().and_then(cache_repo));
        let folder = file
            .as_deref()
            .filter(|_| known.added_by != "config")
            .and_then(|file| folder(file, models_dir));
        let label = known.source_quant.clone().unwrap_or_else(|| {
            let named = file.as_deref().or(source).unwrap_or(&known.name);
            file_label(&named.replace('\\', "/"))
        });
        Self {
            name: known.name.clone(),
            own,
            repo,
            folder,
            label,
        }
    }

    /// Whether `wanted` is one of its repo's keys.
    fn repo_key(&self, wanted: &str) -> bool {
        self.repo.as_deref().is_some_and(|repo| {
            repo == wanted
                || repo
                    .rsplit_once('/')
                    .is_some_and(|(_, name)| name == wanted)
        })
    }
}

/// The keys of the models `known`, in the library's order; `entries` give
/// the `[[local_model]]` entries' sources, `models_dir` the models folder.
pub(super) fn keyed<'a>(
    known: impl IntoIterator<Item = &'a Known>,
    entries: &[LocalModel],
    models_dir: &Path,
) -> Vec<Keyed> {
    let models_dir = compared(&models_dir.to_string_lossy());
    let models_dir = models_dir.trim_end_matches('/');
    known
        .into_iter()
        .map(|known| {
            let source = entries
                .iter()
                .find(|entry| known.added_by == "config" && entry.name == known.name)
                .map(|entry| entry.source.as_str());
            Keyed::new(known, source, models_dir)
        })
        .collect()
}

/// The models `wanted` (compared) finds, by place in `keyed`: a model whose
/// name equals it; else the first model or group, in the library's order,
/// with that key.
fn find(keyed: &[Keyed], wanted: &str) -> Option<Vec<usize>> {
    if wanted.is_empty() {
        return None;
    }
    if let Some(at) = keyed.iter().position(|model| model.own[0] == wanted) {
        return Some(vec![at]);
    }
    let members =
        |same: &dyn Fn(&Keyed) -> bool| (0..keyed.len()).filter(|at| same(&keyed[*at])).collect();
    keyed.iter().enumerate().find_map(|(at, model)| {
        if model.own.iter().any(|key| key == wanted) {
            Some(vec![at])
        } else if model.repo_key(wanted) {
            Some(members(&|other| other.repo == model.repo))
        } else if let Some((place, keys)) = &model.folder
            && keys.iter().any(|key| key == wanted)
        {
            Some(members(&|other| {
                other
                    .folder
                    .as_ref()
                    .is_some_and(|(other, _)| other == place)
            }))
        } else {
            None
        }
    })
}

/// The preferred member of `members` (S-9.14).
fn preferred_of(keyed: &[Keyed], members: &[usize]) -> Forgiven {
    let labels: Vec<&str> = members.iter().map(|at| keyed[*at].label.as_str()).collect();
    preferred(&labels).map_or(Forgiven::Nothing, |at| {
        Forgiven::Model(keyed[members[at]].name.clone())
    })
}

/// What `given` reaches as a forgiving name among `keyed` (S-9.13): the
/// whole name; else, for a name with a `:`, the part before the last `:`
/// with the quant after it, "quant missing" when that looks like a quant
/// (S-9.14) and no member has it, else (a tag such as `:latest`) the
/// preferred member.
pub(crate) fn forgive(keyed: &[Keyed], given: &str) -> Forgiven {
    let given = given.trim();
    if let Some(members) = find(keyed, &compared(given)) {
        return preferred_of(keyed, &members);
    }
    let Some((before, after)) = given.rsplit_once(':') else {
        return Forgiven::Nothing;
    };
    let Some(members) = find(keyed, &compared(before)) else {
        return Forgiven::Nothing;
    };
    let quant = after.trim();
    if let Some(at) = members
        .iter()
        .find(|at| keyed[**at].label.eq_ignore_ascii_case(quant))
    {
        return Forgiven::Model(keyed[*at].name.clone());
    }
    if looks_like_quant(quant) {
        let mut available: Vec<String> = Vec::new();
        for at in &members {
            if !available.contains(&keyed[*at].label) {
                available.push(keyed[*at].label.clone());
            }
        }
        return Forgiven::QuantMissing(Missing {
            model: before.trim().to_owned(),
            quant: quant.to_owned(),
            available,
        });
    }
    preferred_of(keyed, &members)
}

impl Library {
    /// The keys of every local model the library knows, in its order, from
    /// memory: the `[[local_model]]` entries in effect (as the last list
    /// read found them, else not looked for on disk), then the models found
    /// on disk in the last list read.
    pub(crate) fn keyed(&self) -> Vec<Keyed> {
        let entries = self.local_models();
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let listed = last.iter().flatten();
        let mut known: Vec<Known> = entries
            .iter()
            .map(|entry| {
                listed
                    .clone()
                    .find(|known| known.added_by == "config" && known.name == entry.name)
                    .cloned()
                    .unwrap_or_else(|| known::entry(&self.models_dir, None, entry, false))
            })
            .collect();
        for found in listed {
            if found.added_by != "config" && !known.iter().any(|other| other.name == found.name) {
                known.push(found.clone());
            }
        }
        drop(last);
        keyed(&known, &entries, &self.models_dir)
    }
}

#[cfg(test)]
#[path = "forgiving-tests.rs"]
mod tests;
