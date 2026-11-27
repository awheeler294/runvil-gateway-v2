//! Asking Hugging Face about a repo that is not on the computer (S-9.18),
//! for `GET /admin/model-info`, without downloading anything.
//!
//! Two lookups run side by side (decision 511), with the token of S-17.5
//! the route chose, and one record of a refused token for both, so a token
//! Hugging Face refuses is read again without it (S-17.6):
//! - the repo's file list (S-17.3, with its 15 seconds to connect and 60
//!   for each read, and its own size limits), within the same
//!   [`MODEL_API_LIMIT`] in all, all its pages together (the spec gives the
//!   question's file list no overall limit; a proposed decision of 16.37),
//!   gives `gguf` (any `.gguf` file) and `vision` (any `.gguf` file whose
//!   path holds `mmproj`, in any letter case);
//! - Hugging Face's model API, `GET <base>/api/models/<org>/<repo>`, within
//!   [`MODEL_API_LIMIT`] in all and read up to [`MAX_PAGE`], gives
//!   `embedding`: a tag `sentence-transformers` or `feature-extraction`, or
//!   `pipeline_tag` `sentence-similarity` or `feature-extraction`.
//!
//! Any failure (not found, refused, no network, too slow, too large, not
//! readable) reads as `false`. Nothing is kept, and no token is logged.

use std::time::Duration;

use serde_json::Value;

use super::Hf;
use crate::download::hub::{Body, Hub, Retry, encode_part, read_at_most};
use crate::download::list;

/// How long Hugging Face's model API may take, in all (S-9.18); the file
/// list has the same, so the whole question ends within it.
pub(crate) const MODEL_API_LIMIT: Duration = Duration::from_secs(15);

/// The most bytes of a model page read (decision 511): more reads as
/// `false`.
pub(super) const MAX_PAGE: usize = 8 * 1024 * 1024;

/// The tags that show an embedding model (S-9.18).
const EMBEDDING_TAGS: [&str; 2] = ["sentence-transformers", "feature-extraction"];

/// The pipeline tags that show an embedding model (S-9.18).
const EMBEDDING_PIPELINES: [&str; 2] = ["sentence-similarity", "feature-extraction"];

/// What Hugging Face says about a repo (S-9.18); `false` where it could
/// not be asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RepoFacts {
    /// The repo has a `.gguf` file.
    pub(crate) gguf: bool,
    /// The repo has a `.gguf` file whose path holds `mmproj`.
    pub(crate) vision: bool,
    /// Its model page shows an embedding model.
    pub(crate) embedding: bool,
}

impl Hf {
    /// What Hugging Face says about `org/repo`, asked with `token` (chosen
    /// by S-17.5's rule).
    pub(crate) async fn ask_about(&self, token: Option<&str>, org: &str, repo: &str) -> RepoFacts {
        ask(self.hub(token), org, repo, MODEL_API_LIMIT).await
    }
}

/// What Hugging Face, through `hub`, says about `org/repo`, each lookup
/// given `limit` in all.
pub(super) async fn ask(hub: Hub, org: &str, repo: &str, limit: Duration) -> RepoFacts {
    // One record of a refused token for the whole question (S-17.6).
    let hub = hub.retrying(Retry::Load);
    let files = async {
        match tokio::time::timeout(limit, list::list(&hub, org, repo)).await {
            Ok(Ok(files)) => files.into_iter().map(|file| file.path).collect(),
            Ok(Err(error)) => {
                tracing::debug!(
                    "asking about {org}/{repo}: {}",
                    error.text(&format!("{org}/{repo}"), list::Advice::Settings)
                );
                Vec::new()
            }
            Err(_) => {
                tracing::debug!(
                    "asking about {org}/{repo}: the file list took more than {} seconds",
                    limit.as_secs()
                );
                Vec::new()
            }
        }
    };
    let embedding = async {
        tokio::time::timeout(limit, embedding(&hub, org, repo))
            .await
            .unwrap_or(false)
    };
    let (paths, embedding): (Vec<String>, bool) = tokio::join!(files, embedding);
    let ggufs: Vec<String> = paths
        .iter()
        .map(|path| path.to_ascii_lowercase())
        .filter(|path| {
            std::path::Path::new(path)
                .extension()
                .is_some_and(|extension| extension == "gguf")
        })
        .collect();
    RepoFacts {
        gguf: !ggufs.is_empty(),
        vision: ggufs.iter().any(|path| path.contains("mmproj")),
        embedding,
    }
}

/// Whether the model page of `org/repo` shows an embedding model; `false`
/// when it cannot be read.
async fn embedding(hub: &Hub, org: &str, repo: &str) -> bool {
    let url = format!(
        "{}/api/models/{}/{}",
        hub.base(),
        encode_part(org),
        encode_part(repo)
    );
    let Ok(response) = hub.get(&url, None).await else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    let Ok(Body::Whole(body)) = read_at_most(response, MAX_PAGE).await else {
        return false;
    };
    let Ok(page) = serde_json::from_slice::<Value>(&body) else {
        return false;
    };
    let tagged = page["tags"].as_array().is_some_and(|tags| {
        tags.iter()
            .filter_map(Value::as_str)
            .any(|tag| EMBEDDING_TAGS.contains(&tag))
    });
    let pipeline = page["pipeline_tag"]
        .as_str()
        .is_some_and(|tag| EMBEDDING_PIPELINES.contains(&tag));
    tagged || pipeline
}

#[cfg(test)]
#[path = "question-tests.rs"]
mod tests;
