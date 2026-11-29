//! One model of the list, `GET /v1/models/{id}` (S-9.6): the name matched
//! as S-9.10 says with the forms S-9.11 gives the route (an exact name, an
//! alias or a public name, a repo's plain name included; no forgiving
//! names, no location codes), answered with the very entry `GET /v1/models`
//! shows for it, or why not. Nothing is read from disk.

use serde_json::Value;

use super::Models;
use crate::library::hide::{is_location, public_name};
use crate::library::names::{Forms, Matcher, Reached, missing};
use crate::settings::alias::Alias;
use crate::settings::online::OnlineModel;

/// What `GET /v1/models/{id}` answers.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum One {
    /// The list's entry for it, as JSON.
    Entry(Vec<u8>),
    /// No model has that name: the name its 404 gives (S-9.15, S-9.10).
    Unknown(String),
    /// A model the Gateway knows that is not in the list now: the name its
    /// 404 gives.
    NotReady(String),
}

impl Models {
    /// The answer for `given`, with the online models `online`, the
    /// library's order `order`, the aliases `aliases` and the ready speech
    /// models `speech`, a speech model named by its exact name (S-9.6); or
    /// why the list could not be built.
    pub(crate) fn one(
        &self,
        given: &str,
        online: &[OnlineModel],
        order: &[String],
        aliases: &[Alias],
        speech: &[String],
    ) -> Result<One, String> {
        let (rows, copies) = self.shown(order, online, aliases);
        let (local, online_names) = self.names_in(order, online, &self.ready_in(order));
        let loaded = |name: &str| self.is_ready(name);
        let matcher = Matcher {
            local: &local,
            online: &online_names,
            aliases,
            loaded: &loaded,
            code: &|_| None,
            forgiving: None,
        };
        let reached = matcher.reach(given, Forms::Aliases);
        let exact = local.iter().chain(&online_names).any(|name| name == given);
        let alias = matcher.alias(given).filter(|_| !exact);
        let id = match &reached {
            Reached::Nothing if speech.iter().any(|id| id == given) => Some(given.to_owned()),
            Reached::Dangling(_) | Reached::Nothing | Reached::QuantMissing(_) => {
                return Ok(One::Unknown(missing(given, &reached)));
            }
            _ if alias.is_some() => copies
                .iter()
                .find(|copy| alias.is_some_and(|alias| alias.name == copy.name))
                .map(|copy| copy.name.clone()),
            Reached::Local(name) => {
                let of = |id: &dyn Fn(&str) -> bool| {
                    rows.iter()
                        .find(|(model, (shown, _, _))| model == name && id(shown))
                        .map(|(_, (shown, _, _))| shown.clone())
                };
                of(&|shown| shown == given).or_else(|| of(&|shown| shown == public_name(name)))
            }
            Reached::Online(name) => online_names.contains(name).then(|| name.clone()),
        };
        let not_ready = || {
            One::NotReady(if is_location(given) {
                public_name(given)
            } else {
                given.to_owned()
            })
        };
        let Some(id) = id else {
            return Ok(not_ready());
        };
        let list: Value = serde_json::from_slice(&self.list_with(online, order, aliases, speech)?)
            .map_err(|error| error.to_string())?;
        let entry = list["data"]
            .as_array()
            .and_then(|data| data.iter().find(|entry| entry["id"] == id.as_str()));
        match entry {
            Some(entry) => serde_json::to_vec(entry)
                .map(One::Entry)
                .map_err(|error| error.to_string()),
            None => Ok(not_ready()),
        }
    }
}

#[cfg(test)]
#[path = "one-tests.rs"]
mod tests;
