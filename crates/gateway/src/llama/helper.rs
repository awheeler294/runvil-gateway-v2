//! The default embedding model and its helper (S-15.36, S-15.37): which
//! model `[local] embedding_model` names, its GGUF repo and what is
//! downloaded for it, and where the helper runs (`[local]
//! embedding_device`, `auto` decided from the cards when the helper is
//! added). The helper itself is a local model the Gateway adds on first
//! need ([`crate::llama::loads::Loads::add_helper`]): an entry of the
//! model list that is never written to any settings file, flagged in
//! [`crate::llama::models::Models`] so that it takes no room (S-10.13).
//! Its routes are in [`routes`] (S-15.40 to S-15.42).

pub(crate) mod routes;

use crate::system::cards::Card;

/// The built-in default embedding model's Hugging Face name (R-63).
pub(crate) const DEFAULT_NAME: &str = "unsloth/bge-small-en-v1.5";

/// The quant downloaded when the name gives none (S-15.36).
const DEFAULT_QUANT: &str = "F16";

/// A card with at least this much memory free takes `auto`'s helper
/// (S-15.37): 1 GiB.
const FREE_FOR_CARD: u64 = 1_073_741_824;

/// The embedding model in effect and what it is downloaded as (S-15.36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Names {
    /// Its name: `[local] embedding_model` without surrounding spaces, or
    /// the built-in default's when that is left out or blank. It is the
    /// helper's name too (S-15.37).
    pub(crate) name: String,
    /// Its GGUF repo: the name's own repo when it holds `gguf` as a whole
    /// word (split at anything that is not a letter or digit, any letter
    /// case), else `<repo>-GGUF`.
    pub(crate) gguf_repo: String,
    /// The quant downloaded: the name's `:QUANT`, else `F16`.
    pub(crate) quant: String,
}

impl Names {
    /// The names for the `[local] embedding_model` setting `setting`.
    pub(crate) fn of(setting: Option<&str>) -> Self {
        let name = setting
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(DEFAULT_NAME);
        let (repo, quant) = match name.split_once(':') {
            Some((repo, quant)) => (repo, quant),
            None => (name, DEFAULT_QUANT),
        };
        let gguf = repo
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word.eq_ignore_ascii_case("gguf"));
        Self {
            name: name.to_owned(),
            gguf_repo: if gguf {
                repo.to_owned()
            } else {
                format!("{repo}-GGUF")
            },
            quant: quant.to_owned(),
        }
    }

    /// What is downloaded: `<GGUF repo>:<QUANT>`.
    pub(crate) fn download(&self) -> String {
        format!("{}:{}", self.gguf_repo, self.quant)
    }

    /// Whether the setting names a model other than the built-in default.
    pub(crate) fn custom(&self) -> bool {
        !self.name.eq_ignore_ascii_case(DEFAULT_NAME)
    }

    /// Whether `given` names the embedding model in a form a request may
    /// use (S-15.32): its name, its GGUF repo or `<GGUF repo>:<QUANT>`,
    /// letter case ignored.
    pub(crate) fn is_form(&self, given: &str) -> bool {
        given.eq_ignore_ascii_case(&self.name)
            || given.eq_ignore_ascii_case(&self.gguf_repo)
            || given.eq_ignore_ascii_case(&self.download())
    }
}

/// S-15.39 step 1's message for a name too short, too long or holding a
/// control character.
const LENGTH: &str = "local.embedding_model must be a Hugging Face repo id of 1 to 512 characters";

/// S-15.39 step 1's message for a name that is not `org/repo` or
/// `org/repo:QUANT`.
const SHAPE: &str = "local.embedding_model: the Gateway runs embedding models as GGUF files in the model server; give org/repo or org/repo:QUANT";

/// S-15.39's step 1 for `name`: 1 to 512 characters without control
/// characters once surrounding spaces are removed, and `org/repo` or
/// `org/repo:QUANT`; the problem's message when it fails.
pub(crate) fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    let length = name.chars().count();
    if !(1..=512).contains(&length) || name.chars().any(char::is_control) {
        return Some(LENGTH);
    }
    let with_quant = if name.contains(':') {
        name.to_owned()
    } else {
        format!("{name}:{DEFAULT_QUANT}")
    };
    crate::download::pick::parse_source(&with_quant)
        .is_err()
        .then_some(SHAPE)
}

/// The helper's `--n-gpu-layers` for `auto` (S-15.37): -1 (every layer on
/// the card) when some card the model server reports has at least 1 GiB
/// free or is an Apple chip, else 0.
pub(crate) fn auto_layers(cards: &[Card]) -> i64 {
    let room = cards
        .iter()
        .any(|card| card.vendor == "apple" || card.free_bytes >= FREE_FOR_CARD);
    if room { -1 } else { 0 }
}

#[cfg(test)]
#[path = "helper-tests.rs"]
mod tests;
