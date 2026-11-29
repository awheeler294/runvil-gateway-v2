//! The library's order of every local model it knows (S-9.7), the aliases
//! in effect (S-9.12), and the one matcher of a model name in a request
//! (S-9.10 steps 1 to 5, with S-9.11's forms), used by chat, the model
//! list, the load, unload and load-progress routes and model details. It
//! matches against names the Gateway already holds and reads nothing from
//! disk (decision 505). Forgiving names (step 5, [`super::forgiving`]) are
//! tried only when the caller gives the library's keys: chat with the key
//! or the sign-in cookie, and the load routes.

use std::sync::{Arc, PoisonError};

use super::Library;
use super::forgiving::{Forgiven, Keyed, Missing, forgive};
use super::hide::{is_location, public_name};
use super::known::Known;
use crate::download::label::preferred;
use crate::settings::alias::Alias;

/// Which forms of name a route takes beside exact and public names
/// (S-9.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Forms {
    /// Aliases: the model-round routes, `GET /v1/models/{id}` and model
    /// details.
    Aliases,
    /// Location codes (S-3.11): the load, unload and load-progress routes.
    Codes,
    /// Neither: `POST /tokenize`, `POST /detokenize` and `GET /props`.
    Plain,
}

/// What a model name in a request reaches (S-9.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reached {
    /// The local model of that name.
    Local(String),
    /// The online model of that name (section 16).
    Online(String),
    /// An alias whose `model` matches nothing: that `model`.
    Dangling(String),
    /// A forgiving name's quant that is not on the computer (S-9.13).
    QuantMissing(Missing),
    /// Nothing (S-9.15).
    Nothing,
}

/// What a name is matched against, all held in memory.
pub(crate) struct Matcher<'a> {
    /// Every local model's name, in the library's order.
    pub(crate) local: &'a [String],
    /// Every online model's name.
    pub(crate) online: &'a [String],
    /// The aliases in effect.
    pub(crate) aliases: &'a [Alias],
    /// Whether a local model's server is running and ready.
    pub(crate) loaded: &'a dyn Fn(&str) -> bool,
    /// A location's location code (S-3.11).
    pub(crate) code: &'a dyn Fn(&str) -> Option<String>,
    /// The library's keys for forgiving names (S-9.13), only where the
    /// route and the caller's credentials take them (S-9.11); `None`
    /// otherwise.
    pub(crate) forgiving: Option<&'a [Keyed]>,
}

impl Matcher<'_> {
    /// What `given` reaches on a route taking `forms` (S-9.10): (1) an
    /// exact name, online models first, letter case counting; (2) with
    /// [`Forms::Codes`], a location code; (3) with [`Forms::Aliases`], an
    /// alias, its `model` then looked up by steps 1 and 4 only; (4) the
    /// public name of models named by their location, exact text, the
    /// loaded one first, else the first in the library's order, then a
    /// repo's plain name (S-9.22); (5) when
    /// [`Self::forgiving`] is given, a forgiving name (S-9.13).
    pub(crate) fn reach(&self, given: &str, forms: Forms) -> Reached {
        if let Some(reached) = self.exact(given) {
            return reached;
        }
        if forms == Forms::Codes
            && let Some(name) = self
                .local
                .iter()
                .find(|name| is_location(name) && (self.code)(name).as_deref() == Some(given))
        {
            return Reached::Local(name.clone());
        }
        if forms == Forms::Aliases
            && let Some(alias) = self.alias(given)
        {
            return self
                .exact(&alias.model)
                .or_else(|| self.public(&alias.model))
                .unwrap_or_else(|| Reached::Dangling(alias.model.clone()));
        }
        if let Some(reached) = self.public(given) {
            return reached;
        }
        match self.forgiving.map(|keyed| forgive(keyed, given)) {
            Some(Forgiven::Model(name)) => Reached::Local(name),
            Some(Forgiven::QuantMissing(missing)) => Reached::QuantMissing(missing),
            Some(Forgiven::Nothing) | None => Reached::Nothing,
        }
    }

    /// The alias `given` names (S-9.10 step 3): surrounding spaces removed
    /// and letter case ignored.
    pub(crate) fn alias(&self, given: &str) -> Option<&Alias> {
        named_alias(self.aliases, given)
    }

    /// Step 1: the model named exactly `given`, an online one first.
    fn exact(&self, given: &str) -> Option<Reached> {
        if self.online.iter().any(|name| name == given) {
            return Some(Reached::Online(given.to_owned()));
        }
        self.local
            .iter()
            .any(|name| name == given)
            .then(|| Reached::Local(given.to_owned()))
    }

    /// Step 4: of the models named by their location whose public name is
    /// `given`, the loaded one, else the first; else, for a repo's plain
    /// name `org/repo`, the preferred quant of the models named
    /// `org/repo:QUANT` (S-9.14, S-9.22), loaded or not.
    fn public(&self, given: &str) -> Option<Reached> {
        let mut named = self
            .local
            .iter()
            .filter(|name| has_public_name(name, given));
        let Some(first) = named.clone().next() else {
            return self.bare(given);
        };
        let chosen = named.find(|name| (self.loaded)(name)).unwrap_or(first);
        Some(Reached::Local(chosen.clone()))
    }

    /// The preferred quant of the repo `given` names by its plain name
    /// (S-9.22), exact text.
    fn bare(&self, given: &str) -> Option<Reached> {
        let members: Vec<(&String, &str)> = self
            .local
            .iter()
            .filter_map(|name| match repo_of(name) {
                Some((repo, quant)) if repo == given => Some((name, quant)),
                _ => None,
            })
            .collect();
        let labels: Vec<&str> = members.iter().map(|(_, quant)| *quant).collect();
        let (name, _) = members.get(preferred(&labels)?)?;
        Some(Reached::Local((*name).clone()))
    }
}

/// The name a refusal of `reached`, asked for as `given`, names (S-9.10,
/// S-9.15): an alias's `model` by its public name, so no path is shown
/// (S-3.10); else the name as given.
pub(crate) fn missing(given: &str, reached: &Reached) -> String {
    match reached {
        Reached::Dangling(model) => public_name(model),
        _ => given.to_owned(),
    }
}

impl Library {
    /// The names of every local model the library knows, in its order: the
    /// `[[local_model]]` entries in effect, in the file's order, then the
    /// models found on disk in the last list read (none before the first
    /// look). Nothing is read from disk.
    pub(crate) fn order(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .local_models()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        for known in last.iter().flatten() {
            if known.added_by != "config" && !names.contains(&known.name) {
                names.push(known.name.clone());
            }
        }
        names
    }

    /// The `[[alias]]` entries in effect (S-9.12).
    pub(crate) fn aliases(&self) -> Arc<Vec<Alias>> {
        Arc::clone(&self.aliases.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Takes `aliases` into effect: at start-up and at each apply (S-2.26).
    pub(crate) fn set_aliases(&self, aliases: Vec<Alias>) {
        *self.aliases.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(aliases);
    }

    /// The `model` of the alias `given` names (S-9.10 step 3), if any.
    pub(crate) fn alias_model(&self, given: &str) -> Option<String> {
        named_alias(&self.aliases(), given).map(|alias| alias.model.clone())
    }

    /// What `given` reaches among `known` (in the library's order) on a
    /// route taking `forms`, without online models; with `forgiving`, also
    /// as a forgiving name among `known` (S-9.13).
    pub(super) fn matched(
        &self,
        known: &[Known],
        given: &str,
        forms: Forms,
        forgiving: bool,
    ) -> Reached {
        let names: Vec<String> = known.iter().map(|model| model.name.clone()).collect();
        let keyed = forgiving
            .then(|| super::forgiving::keyed(known, &self.local_models(), &self.models_dir));
        let aliases = self.aliases();
        let loaded = |name: &str| self.is_loaded(name);
        let code = |name: &str| self.codes.code(name);
        let matcher = Matcher {
            local: &names,
            online: &[],
            aliases: &aliases,
            loaded: &loaded,
            code: &code,
            forgiving: keyed.as_deref(),
        };
        matcher.reach(given, forms)
    }
}

/// The alias of `aliases` that `given` names: surrounding spaces removed
/// and letter case ignored (S-9.10 step 3).
fn named_alias<'a>(aliases: &'a [Alias], given: &str) -> Option<&'a Alias> {
    let wanted = given.trim();
    aliases
        .iter()
        .find(|alias| alias.name.eq_ignore_ascii_case(wanted))
}

/// The repo `org/repo` and quant of a Hugging Face repo's model, one named
/// `org/repo:QUANT` (S-9.8, S-9.22): each part of the repo letters, digits,
/// `-`, `_` and `.`, and not `.` or `..` (S-9.18's shape), a quant after
/// the last `:`; never a location, nor an Ollama tag (`ollama/...`).
pub(crate) fn repo_of(name: &str) -> Option<(&str, &str)> {
    if is_location(name) {
        return None;
    }
    let (repo, quant) = name.rsplit_once(':')?;
    let (org, model) = repo.split_once('/')?;
    (shaped_part(org) && shaped_part(model) && org != "ollama" && !quant.trim().is_empty())
        .then_some((repo, quant))
}

/// Whether `part` is a part of S-9.18's repo shape: letters, digits, `-`,
/// `_` and `.`, and not empty, `.` or `..`.
pub(crate) fn shaped_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Whether `name` is a location whose public name is `given`.
fn has_public_name(name: &str, given: &str) -> bool {
    is_location(name) && public_name(name) == given
}

#[cfg(test)]
#[path = "names-tests.rs"]
mod tests;
