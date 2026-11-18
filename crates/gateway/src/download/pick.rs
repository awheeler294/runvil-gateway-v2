//! A Hugging Face model's `source` (S-18.2) and which files of the repo
//! make up its version (S-17.16).
//!
//! The MVP picks the model files of one quant; projectors (S-14.34), helper
//! files (S-15.29) and the version labels of the version list (S-9.14) are
//! stage 2.

use super::list::RepoFile;

/// A `source` of the shape `org/repo:QUANT` (S-18.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HfSource {
    /// The repo's owner.
    pub(crate) org: String,
    /// The repo's own name.
    pub(crate) repo: String,
    /// The quant, such as `Q4_K_M`.
    pub(crate) quant: String,
}

impl HfSource {
    /// `org/repo`.
    pub(crate) fn repo_name(&self) -> String {
        format!("{}/{}", self.org, self.repo)
    }
}

/// Whether `part` is a non-empty part, not `.` or `..`, of only ASCII
/// letters, digits, `-`, `_` and `.` (S-18.2).
fn valid_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

/// Reads `text` as `org/repo:QUANT`, split at the last `:` (S-18.2), with
/// S-18.2's messages.
pub(crate) fn parse_source(text: &str) -> Result<HfSource, String> {
    let Some((repo, quant)) = text.rsplit_once(':') else {
        return Err(format!(
            "\"{text}\" should look like org/repo:QUANT (for example ggml-org/gemma-3-1b-it-GGUF:Q4_K_M)"
        ));
    };
    let parts: Vec<&str> = repo.split('/').collect();
    let [org, name] = parts.as_slice() else {
        return Err(format!(
            "\"{repo}\" is not a Hugging Face repo name (org/repo)"
        ));
    };
    if !valid_part(org) || !valid_part(name) {
        return Err(format!(
            "\"{repo}\" is not a Hugging Face repo name (org/repo)"
        ));
    }
    if !valid_part(quant) {
        return Err(format!(
            "\"{quant}\" is not a quant name (for example Q4_K_M)"
        ));
    }
    Ok(HfSource {
        org: (*org).to_owned(),
        repo: (*name).to_owned(),
        quant: quant.to_owned(),
    })
}

/// The file name: the path's last part.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Whether `path` is a model file (S-17.16): it ends `.gguf` in any letter
/// case, none of its parts is empty, `.` or `..` or holds a `\` (nor, so
/// it can never name a second stream of a file on Windows, a `:`), and it
/// is neither a projector (`mmproj` in its file name) nor a calibration
/// file (a file name starting with `imatrix`).
pub(crate) fn is_model_file(path: &str) -> bool {
    let lower = file_name(path).to_ascii_lowercase();
    has_extension(&lower, "gguf")
        && path.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':'])
        })
        && !lower.contains("mmproj")
        && !lower.starts_with("imatrix")
}

/// Whether the file name `name` ends `.<extension>`, letter case ignored.
fn has_extension(name: &str, extension: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

/// Whether `path` holds `quant` as a whole word, letter case ignored: the
/// character before is the start or one of `-_./`, the one after the end
/// or one of `-./` (S-17.16).
fn holds_quant(path: &str, quant: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let quant = quant.to_ascii_lowercase();
    if quant.is_empty() {
        return false;
    }
    let bytes = path.as_bytes();
    path.match_indices(&quant).any(|(at, _)| {
        let before = at.checked_sub(1).and_then(|i| bytes.get(i));
        let after = bytes.get(at + quant.len());
        before.is_none_or(|byte| b"-_./".contains(byte))
            && after.is_none_or(|byte| b"-./".contains(byte))
    })
}

/// `<prefix>` and `<NNNNN>` when `name` is `<prefix>-00001-of-<NNNNN>.gguf`
/// (five digits, `.gguf` in any letter case).
fn first_part(name: &str) -> Option<(&str, &str)> {
    let stem = name.get(..name.len().checked_sub(5)?)?;
    if !name[stem.len()..].eq_ignore_ascii_case(".gguf") {
        return None;
    }
    let (rest, count) = stem.rsplit_once("-of-")?;
    let prefix = rest.strip_suffix("-00001")?;
    (count.len() == 5 && count.bytes().all(|byte| byte.is_ascii_digit())).then_some((prefix, count))
}

/// The files of `source`'s version in `files`, model files first in order
/// (every part of a split version), as S-17.16 picks them.
pub(crate) fn version_files(files: &[RepoFile], quant: &str) -> Result<Vec<RepoFile>, String> {
    let candidates: Vec<&RepoFile> = files
        .iter()
        .filter(|file| is_model_file(&file.path) && holds_quant(&file.path, quant))
        .collect();
    if let Some((file, (prefix, count))) = candidates
        .iter()
        .find_map(|file| first_part(file_name(&file.path)).map(|split| (file, split)))
    {
        let folder = file
            .path
            .strip_suffix(file_name(&file.path))
            .unwrap_or_default();
        let total: u32 = count
            .parse()
            .map_err(|_| format!("bad part count in {}", file.path))?;
        let extension = file.path.get(file.path.len() - 5..).unwrap_or(".gguf");
        return (1..=total)
            .map(|n| {
                let path = format!("{folder}{prefix}-{n:05}-of-{count}{extension}");
                files
                    .iter()
                    .find(|listed| listed.path == path)
                    .cloned()
                    .ok_or_else(|| format!("split model is missing shard {path}"))
            })
            .collect();
    }
    let chosen = candidates.into_iter().min_by(|a, b| {
        a.path
            .len()
            .cmp(&b.path.len())
            .then_with(|| a.path.cmp(&b.path))
    });
    if let Some(file) = chosen {
        Ok(vec![file.clone()])
    } else {
        let mut model_files: Vec<&str> = files
            .iter()
            .filter(|file| is_model_file(&file.path))
            .map(|file| file.path.as_str())
            .collect();
        model_files.sort_unstable();
        let listed = if model_files.is_empty() {
            "none".to_owned()
        } else {
            model_files.join(", ")
        };
        Err(format!(
            "no GGUF file for quant \"{quant}\". Files in the repo: {listed}"
        ))
    }
}

#[cfg(test)]
#[path = "pick-tests.rs"]
mod tests;
