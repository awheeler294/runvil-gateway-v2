//! What a model's file says (S-9.16): its quant from the header's file
//! type, whether it is an embedding model, and its native context.
//!
//! The MVP's `[[local_model]]` entries have no `extra_args` or projector
//! keys, so embedding starts at the header's pooling type (the entry's
//! `kind`, when set, comes first where it is read: the model list), and
//! vision is decided by the projector a download recorded. A load reads
//! what the model list shows ([`at_load`], decision 506).

use std::path::Path;

use super::gguf::{self, Header};
use super::known::file_title;
use crate::llama::models::FileFacts;
use crate::settings::LocalModel;

/// llama.cpp's `llama_ftype` names, by number (S-9.16).
const FILE_TYPES: [(u64, &str); 33] = [
    (0, "F32"),
    (1, "F16"),
    (2, "Q4_0"),
    (3, "Q4_1"),
    (7, "Q8_0"),
    (8, "Q5_0"),
    (9, "Q5_1"),
    (10, "Q2_K"),
    (11, "Q3_K_S"),
    (12, "Q3_K_M"),
    (13, "Q3_K_L"),
    (14, "Q4_K_S"),
    (15, "Q4_K_M"),
    (16, "Q5_K_S"),
    (17, "Q5_K_M"),
    (18, "Q6_K"),
    (19, "IQ2_XXS"),
    (20, "IQ2_XS"),
    (21, "Q2_K_S"),
    (22, "IQ3_XS"),
    (23, "IQ3_XXS"),
    (24, "IQ1_S"),
    (25, "IQ4_NL"),
    (26, "IQ3_S"),
    (27, "IQ3_M"),
    (28, "IQ2_S"),
    (29, "IQ2_M"),
    (30, "IQ4_XS"),
    (31, "IQ1_M"),
    (32, "BF16"),
    (36, "TQ1_0"),
    (37, "TQ2_0"),
    (38, "MXFP4_MOE"),
];

/// Architectures that are embedding models only when no tensor is named
/// `cls.*` (S-9.16).
const EMBEDDING_ARCHITECTURES: [&str; 10] = [
    "modern-bert",
    "nomic-bert",
    "nomic-bert-moe",
    "neo-bert",
    "jina-bert-v2",
    "jina-bert-v3",
    "eurobert",
    "gemma-embedding",
    "pangu-embedded",
    "llama-embed",
];

/// Words in a model's names that make it an embedding model (S-9.16).
const EMBEDDING_WORDS: [&str; 8] = [
    "nomic-embed",
    "llama-embed",
    "embed-text",
    "embedding",
    "bge-",
    "gte-",
    "e5-",
    "minilm",
];

/// The quant named by a header's `general.file_type`, if llama.cpp's table
/// names it.
pub(crate) fn file_type_name(file_type: u64) -> Option<&'static str> {
    FILE_TYPES
        .iter()
        .find(|(number, _)| *number == file_type)
        .map(|(_, name)| *name)
}

/// The header's context length, when above 0.
pub(crate) fn native_context(header: Option<&Header>) -> Option<u64> {
    header
        .and_then(|header| header.context_length)
        .filter(|length| *length > 0)
}

/// Whether the model is an embedding model (S-9.16), from its header, if
/// it could be read, and `names`: its `org/repo` and its file's name.
pub(crate) fn embedding(header: Option<&Header>, names: &[&str]) -> bool {
    if let Some(pooling) = header.and_then(|header| header.pooling_type) {
        return matches!(pooling, 1..=3);
    }
    let names: Vec<String> = names
        .iter()
        .copied()
        .chain(
            header
                .into_iter()
                .flat_map(|header| header.names.iter().map(String::as_str)),
        )
        .map(|name| name.rsplit('/').next().unwrap_or(name).to_lowercase())
        .collect();
    if names.iter().any(|name| name.contains("rerank")) {
        return false;
    }
    if let Some(header) = header {
        let architecture = header.architecture.as_deref().unwrap_or_default();
        if architecture == "bert" {
            return false;
        }
        if EMBEDDING_ARCHITECTURES.contains(&architecture) {
            return header.cls_tensor == Some(false);
        }
    }
    names
        .iter()
        .any(|name| EMBEDDING_WORDS.iter().any(|word| name.contains(word)))
}

/// What the model list needs from the file `file` that `model` loads
/// from (S-9.2, S-9.16), read once, when it loads (decision 506): whether
/// its header and names (its `source`'s `org/repo`, its file's name)
/// make it an embedding model, its quant (a `source` `org/repo:QUANT`'s,
/// else `name_quant`, the `QUANT` of the `org/repo:QUANT` a model found on
/// disk was downloaded or cached as, else the header's file type) and its
/// native context. A file that cannot be read leaves them unknown, and only
/// the names decide embedding.
pub(crate) fn at_load(model: &LocalModel, file: &Path, name_quant: Option<&str>) -> FileFacts {
    let header = gguf::read(file);
    let hub = (!crate::download::is_path_or_link(&model.source)).then_some(model.source.as_str());
    let (repo, source_quant) = match hub.map(|source| source.rsplit_once(':')) {
        Some(Some((repo, quant))) => (Some(repo), Some(quant)),
        Some(None) => (hub, None),
        None => (None, None),
    };
    let title = file_title(&file.to_string_lossy());
    let names: Vec<&str> = repo.into_iter().chain([title.as_str()]).collect();
    FileFacts {
        embedding: embedding(header.as_ref(), &names),
        quant: source_quant
            .or(name_quant)
            .filter(|quant| !quant.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                header
                    .as_ref()
                    .and_then(|header| header.file_type)
                    .and_then(file_type_name)
                    .map(str::to_owned)
            }),
        native_context: native_context(header.as_ref()),
    }
}

#[cfg(test)]
#[path = "facts-tests.rs"]
mod tests;
