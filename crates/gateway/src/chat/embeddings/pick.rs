//! Which model answers an embeddings request (S-15.32) and the default
//! embedding helper's turn (S-15.36, S-15.37). Before the usual rules
//! (S-4.1, S-9.10):
//!
//! - `model` names the default embedding model (its name, its GGUF repo
//!   or `<GGUF repo>:<QUANT>`) and no model has exactly that name: the
//!   default embedding model;
//! - `model` names a local model known not to make embeddings: the default
//!   embedding model, and the named model is not loaded;
//! - no `model`: the first loaded, `ready` local model that makes
//!   embeddings; else the one model the Gateway knows when it is not known
//!   not to make embeddings; else the default embedding model.
//!
//! The default embedding model is a configured model of exactly its name
//! when there is one (it answers as configured), else the helper the
//! Gateway adds on first need.

use serde_json::{Map, Value};

use super::super::choose::Chosen;
use super::super::{chosen, with_known};
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::library::names::Forms;
use crate::llama::models::ModelKind;

/// The model that answers.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Picked {
    /// An online model.
    Online(String),
    /// A local model, started as any other is.
    Local(String),
    /// The default embedding helper, to be added if it is not there.
    Helper,
}

/// The model that answers `request`, whose empty `model` has been taken
/// out (S-15.32).
pub(super) fn pick(gate: &Gate, request: &Map<String, Value>) -> Result<Picked, ApiError> {
    let default = || default_model(gate);
    if let Some(Value::String(model)) = request.get("model") {
        if gate.loads.embedding_names().is_form(model) && !exactly_named(gate, model) {
            return Ok(default());
        }
        return Ok(match chosen(gate, request, true, Forms::Aliases)? {
            Chosen::Local(name) => local(gate, name),
            Chosen::Online(name) => Picked::Online(name),
        });
    }
    if let Some(first) = first_embedding(gate) {
        return Ok(local(gate, first));
    }
    let Some(only) = only_known(gate) else {
        return Ok(default());
    };
    Ok(match only {
        Chosen::Local(name) => local(gate, name),
        Chosen::Online(name)
            if online_kind(gate, &name).is_some_and(|kind| kind != "embedding") =>
        {
            default()
        }
        Chosen::Online(name) => Picked::Online(name),
    })
}

/// The local model `name` chosen: the default embedding model instead when
/// it is known not to make embeddings, the helper when it is the helper.
fn local(gate: &Gate, name: String) -> Picked {
    if makes_no_embeddings(gate, &name) {
        default_model(gate)
    } else if gate.models.helper_layers(&name).is_some() {
        Picked::Helper
    } else {
        Picked::Local(name)
    }
}

/// The default embedding model (S-15.36): a configured model with exactly
/// its name, else the helper.
fn default_model(gate: &Gate) -> Picked {
    if gate.loads.embedding_configured() {
        Picked::Local(gate.loads.embedding_names().name)
    } else {
        Picked::Helper
    }
}

/// Whether a model, local or online, has exactly the name `name`.
fn exactly_named(gate: &Gate, name: &str) -> bool {
    gate.chat.providers.has(name)
        || gate
            .models
            .known_in(&gate.library.order())
            .iter()
            .any(|known| known == name)
}

/// The one model the Gateway knows, local or online, when it knows exactly
/// one. The helper is nobody's model to know: the answer never depends on
/// whether it was added earlier (S-15.32).
fn only_known(gate: &Gate) -> Option<Chosen> {
    with_known(gate, true, |(local, online, ..)| {
        let mut names: Vec<Chosen> = local
            .iter()
            .filter(|name| gate.models.helper_layers(name).is_none())
            .map(|name| Chosen::Local(name.clone()))
            .chain(online.iter().map(|name| Chosen::Online(name.clone())))
            .collect();
        if names.len() == 1 { names.pop() } else { None }
    })
}

/// The first loaded, `ready` local model that makes embeddings.
fn first_embedding(gate: &Gate) -> Option<String> {
    gate.models
        .running()
        .into_iter()
        .find(|name| kind_of(gate, name) == Some(ModelKind::Embedding))
}

/// Whether the local model `name` is known not to make embeddings: its
/// kind is known and is another (a model whose file cannot be read yet is
/// asked as named).
fn makes_no_embeddings(gate: &Gate, name: &str) -> bool {
    kind_of(gate, name).is_some_and(|kind| kind != ModelKind::Embedding)
}

/// The kind of the local model `name` when it is known now: as listed
/// while it is ready (its file read at the load, S-9.16), else as its
/// entry's `kind` says; `None` when neither tells (nothing is read from
/// disk, decision 505).
pub(in crate::chat) fn kind_of(gate: &Gate, name: &str) -> Option<ModelKind> {
    gate.models.listed_kind(name).or_else(|| {
        gate.library
            .local_models()
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.kind.as_deref())
            .map(|kind| ModelKind::of(Some(kind)))
    })
}

/// The kind of the online model `name`.
fn online_kind(gate: &Gate, name: &str) -> Option<String> {
    gate.chat
        .providers
        .get()
        .models
        .iter()
        .find(|model| model.name == name)
        .map(|model| model.kind.clone())
}
