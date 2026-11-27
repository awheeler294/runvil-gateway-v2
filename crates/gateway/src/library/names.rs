//! The library's order of every local model it knows (S-9.7), the aliases
//! in effect (S-9.12), and the one matcher of a model name in a request
//! (S-9.10 steps 1 to 4, with S-9.11's forms), used by chat, the model
//! list, the load, unload and load-progress routes and model details. It
//! matches against names the Gateway already holds and reads nothing from
//! disk (decision 505).

use std::sync::{Arc, PoisonError};

use super::Library;
use super::hide::{is_location, public_name};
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
}

impl Matcher<'_> {
    /// What `given` reaches on a route taking `forms` (S-9.10): (1) an
    /// exact name, online models first, letter case counting; (2) with
    /// [`Forms::Codes`], a location code; (3) with [`Forms::Aliases`], an
    /// alias, its `model` then looked up by steps 1 and 4 only; (4) the
    /// public name of models named by their location, exact text, the
    /// loaded one first, else the first in the library's order.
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
        self.public(given).unwrap_or(Reached::Nothing)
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
    /// `given`, the loaded one, else the first.
    fn public(&self, given: &str) -> Option<Reached> {
        let mut named = self
            .local
            .iter()
            .filter(|name| has_public_name(name, given));
        let first = named.clone().next()?;
        let chosen = named.find(|name| (self.loaded)(name)).unwrap_or(first);
        Some(Reached::Local(chosen.clone()))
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

    /// The name of the model `given` names among `known` (in the library's
    /// order) on a route taking `forms`, without online models; `None` for
    /// none (an alias's `model` that matches nothing included).
    pub(super) fn matched(&self, known: &[String], given: &str, forms: Forms) -> Option<String> {
        let aliases = self.aliases();
        let loaded = |name: &str| self.is_loaded(name);
        let code = |name: &str| self.codes.code(name);
        let matcher = Matcher {
            local: known,
            online: &[],
            aliases: &aliases,
            loaded: &loaded,
            code: &code,
        };
        match matcher.reach(given, forms) {
            Reached::Local(name) => Some(name),
            _ => None,
        }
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

/// Whether `name` is a location whose public name is `given`.
fn has_public_name(name: &str, given: &str) -> bool {
    is_location(name) && public_name(name) == given
}

#[cfg(test)]
#[path = "names-tests.rs"]
mod tests;
