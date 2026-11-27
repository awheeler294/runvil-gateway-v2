//! A Hugging Face repo named on `GET /admin/model-info` that is no local
//! model (S-9.18): its shape, and its details from what Hugging Face says.

use super::Details;
use super::names::shaped_part;
use crate::hf::question::RepoFacts;

/// A repo name's parts: `org/repo`, with the quant after `:` when given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shape {
    /// The part before `/`.
    pub(crate) org: String,
    /// The part after `/`.
    pub(crate) repo: String,
    /// The part after `:`, when given.
    pub(crate) quant: Option<String>,
}

/// `given`'s parts when it has the shape `org/repo` or `org/repo:QUANT`,
/// each part letters, digits, `-`, `_` and `.`, and not `.` or `..`
/// (S-9.18; the quant too, decision 1 of 16.37).
pub(crate) fn shape(given: &str) -> Option<Shape> {
    let (repo, quant) = match given.split_once(':') {
        Some((repo, quant)) => (repo, Some(quant)),
        None => (given, None),
    };
    let (org, model) = repo.split_once('/')?;
    (shaped_part(org) && shaped_part(model) && quant.is_none_or(shaped_part)).then(|| Shape {
        org: org.to_owned(),
        repo: model.to_owned(),
        quant: quant.map(str::to_owned),
    })
}

impl Details {
    /// The details of the repo `given` names, with its `quant` and what
    /// Hugging Face says (S-9.18).
    pub(crate) fn of_repo(given: String, quant: Option<String>, facts: RepoFacts) -> Self {
        Self {
            model: given,
            name: None,
            vision: facts.vision,
            embedding: facts.embedding,
            gguf: facts.gguf,
            quant,
            native_context: None,
            size_bytes: None,
            downloaded: false,
            loaded: false,
            load_settings: None,
        }
    }
}

#[cfg(test)]
#[path = "repo-tests.rs"]
mod tests;
