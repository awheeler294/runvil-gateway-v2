//! The repo names the routes take in their path, checked before anything
//! is sent to Hugging Face. The registry hands path pieces over as they
//! appear in the path, not decoded, so an encoded `/` (`%2F`) or `\`
//! (`%5C`) is a `%` here and refused like any other character outside the
//! rules (WHAT-TO-STEAL-CHECK.md, item 1).

use crate::http::error::ApiError;

/// Whether `part` is a path-safe segment (S-17.14): not empty, made of
/// letters, digits, `-`, `_` and `.`, and not only dots.
fn path_safe(part: &str) -> bool {
    !part.is_empty()
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        && !part.bytes().all(|byte| byte == b'.')
}

/// `owner` and `name` for the model page and the model card (S-17.14), or
/// their 400.
pub(super) fn model_page(owner: &str, name: &str) -> Result<(), ApiError> {
    if path_safe(owner) && path_safe(name) {
        Ok(())
    } else {
        Err(ApiError::malformed(format!(
            "repo `{owner}/{name}` is not an owner/name pair of path-safe segments"
        )))
    }
}

/// Whether `part` is a valid part of a repo name (S-17.17): 1 to 96
/// characters of letters, digits, `.`, `_` and `-`, starting and ending
/// with a letter, digit or `_`, without `--` or `..`, and not ending
/// `.git`.
pub(crate) fn repo_part(part: &str) -> bool {
    let edge =
        |byte: Option<&u8>| byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    (1..=96).contains(&part.len())
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        && edge(part.as_bytes().first())
        && edge(part.as_bytes().last())
        && !part.contains("--")
        && !part.contains("..")
        && !part.to_ascii_lowercase().ends_with(".git")
}

/// `owner` and `name` for the version list (S-17.17), or its 400.
pub(super) fn version_list(owner: &str, name: &str) -> Result<(), ApiError> {
    if repo_part(owner) && repo_part(name) {
        Ok(())
    } else {
        Err(ApiError::malformed(format!(
            "Invalid repo: '{owner}/{name}'"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::{model_page, version_list};

    #[test]
    fn s17_14_a_model_page_takes_path_safe_segments() {
        for (owner, name) in [("Qwen", "Qwen3-4B-GGUF"), ("a.b", "c_d"), ("x", ".a")] {
            assert!(model_page(owner, name).is_ok(), "{owner}/{name}");
        }
        for (owner, name) in [
            ("", "x"),
            ("x", ".."),
            ("...", "x"),
            ("a%2Fb", "x"),
            ("x", "a%5Cb"),
            ("x", "a%2e%2e"),
            ("a b", "x"),
            ("ü", "x"),
        ] {
            assert!(model_page(owner, name).is_err(), "{owner}/{name}");
        }
    }

    #[test]
    fn s17_17_a_version_list_takes_a_valid_repo_name() {
        for (owner, name) in [("Qwen", "Qwen3-4B-GGUF"), ("_a", "b_"), ("a.b", "c-d")] {
            assert!(version_list(owner, name).is_ok(), "{owner}/{name}");
        }
        let long = "a".repeat(97);
        for (owner, name) in [
            ("", "x"),
            ("x", long.as_str()),
            ("-a", "x"),
            ("a", "x."),
            ("a--b", "x"),
            ("a", "x..y"),
            ("a", "x.git"),
            ("a", "x.GIT"),
            ("a%2Fb", "x"),
            ("..", "x"),
        ] {
            assert!(version_list(owner, name).is_err(), "{owner}/{name}");
        }
    }
}
