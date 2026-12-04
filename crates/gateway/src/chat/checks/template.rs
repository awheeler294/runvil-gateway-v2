//! Tools on a template that cannot use them (S-5.12): a chat that offers
//! tools or holds tool history is refused before anything is loaded or
//! sent when the model's chat template cannot use tools.
//!
//! Which template: for a model whose server is running, the one the model
//! server reported at load. For one that is not, a template its load
//! settings give the model server counts first: `--chat-template-file
//! <path>` in `extra_args` (the last of `--chat-template` and
//! `--chat-template-file` wins, as for the load), else the entry's
//! `chat_template` text, else its `chat_template_file`, each read as text
//! (an unreadable file counts as unknown; a path starting with `~` is not
//! resolved here and counts as unknown); a built-in template name
//! (`--chat-template <name>`) counts as unknown; only without any of
//! these, the template in the model file's header. An unknown template
//! refuses nothing.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};

use super::{offers_tools, tool_history, unsupported};
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::llama::template::takes_tools;
use crate::settings::{LocalModel, TemplateFile};

/// The largest template file read, in bytes (S-9.19's header limit).
const LARGEST: u64 = 512 * 1024;

/// How long reading a template file may take.
const READ_LIMIT: Duration = Duration::from_secs(5);

/// The refusal of `request` for `name` when it offers tools or holds tool
/// history and the model's template cannot use them.
pub(in crate::chat) async fn refused(
    gate: &Gate,
    name: &str,
    request: &Map<String, Value>,
) -> Result<(), ApiError> {
    if !(offers_tools(request) || tool_history(request)) {
        return Ok(());
    }
    if usable(gate, name).await == Some(false) {
        return Err(unsupported(
            "Client-supplied tools or tool-call history require a GGUF chat template with tool-call support; the current model/template does not advertise tools.",
            None,
        ));
    }
    Ok(())
}

/// Whether the template of `name` can use tools; `None` when unknown.
async fn usable(gate: &Gate, name: &str) -> Option<bool> {
    if let Some(upstream) = gate.models.find(name).and_then(|found| found.upstream) {
        return upstream.template.map(|template| template.takes_tools);
    }
    let entry = gate
        .library
        .local_models()
        .iter()
        .find(|entry| entry.name == name)
        .cloned();
    if let Some(entry) = &entry {
        match given(entry) {
            Given::Text(text) => return Some(takes_tools(&text)),
            Given::File(path) => return read(&path).await.map(|text| takes_tools(&text)),
            Given::Unknown => return None,
            Given::Nothing => {}
        }
    }
    let header = Arc::clone(&gate.library).chat_template(name).await;
    header.ok().flatten().map(|text| takes_tools(&text))
}

/// What a model's load settings give the model server as its template.
enum Given {
    /// A template as text.
    Text(String),
    /// A template file's path.
    File(String),
    /// A template that cannot be read here (a built-in name, or a path
    /// starting with `~`).
    Unknown,
    /// None: the model file's own counts.
    Nothing,
}

/// The template `entry`'s load settings give (S-11.18, S-11.19).
fn given(entry: &LocalModel) -> Given {
    let last = entry
        .extra_args
        .iter()
        .enumerate()
        .rev()
        .find(|(_, arg)| matches!(arg.as_str(), "--chat-template" | "--chat-template-file"));
    if let Some((at, option)) = last {
        return match entry.extra_args.get(at + 1) {
            Some(path) if option == "--chat-template-file" => file(path),
            _ => Given::Unknown,
        };
    }
    if let Some(text) = entry.chat_template() {
        return Given::Text(text.to_owned());
    }
    match entry.template_file() {
        TemplateFile::Path(path) => file(path),
        TemplateFile::Builtin => Given::Unknown,
        TemplateFile::NotSet => Given::Nothing,
    }
}

/// A template file at `path`, unless it starts with `~`.
fn file(path: &str) -> Given {
    if path.starts_with('~') {
        Given::Unknown
    } else {
        Given::File(path.to_owned())
    }
}

/// The text of the template file at `path`; `None` when it cannot be read
/// in time, is not text or is over [`LARGEST`].
async fn read(path: &str) -> Option<String> {
    let path = path.to_owned();
    let reading = tokio::task::spawn_blocking(move || {
        if std::fs::metadata(&path).ok()?.len() > LARGEST {
            return None;
        }
        std::fs::read_to_string(&path).ok()
    });
    tokio::time::timeout(READ_LIMIT, reading)
        .await
        .ok()?
        .ok()
        .flatten()
}

#[cfg(test)]
#[path = "template-tests.rs"]
mod tests;
