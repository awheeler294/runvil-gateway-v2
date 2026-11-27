//! The local models as the library knows them: the `[[local_model]]`
//! entries, then the models found on disk ([`super::disk`]), each once
//! (S-19.3).

use std::path::{Path, PathBuf};

use super::disk::Sources;
use super::disk::folder::FolderModel;
use super::disk::ollama::Tag;
use super::found::{self, Version};
use super::hide::is_location;
use crate::download::pick;
use crate::settings::LocalModel;

/// A local model as the library knows it.
#[derive(Debug, Clone)]
pub(super) struct Known {
    pub(super) name: String,
    pub(super) title: String,
    pub(super) author: String,
    /// The library's `quant` (S-9.7).
    pub(super) quant: String,
    /// `org/repo:QUANT`, for a model from Hugging Face.
    pub(super) repo: Option<String>,
    /// The `QUANT` of an `org/repo:QUANT` source.
    pub(super) source_quant: Option<String>,
    /// Its files, model files first, when every one is on disk.
    pub(super) files: Option<Vec<PathBuf>>,
    pub(super) size: u64,
    pub(super) location: Option<&'static str>,
    pub(super) removable: bool,
    pub(super) added_by: &'static str,
    /// It has a vision part (S-9.16).
    pub(super) vision: bool,
    /// The entry's context, for a `[[local_model]]`.
    pub(super) context: Option<u32>,
    /// The Ollama tag it is (S-19.11), loaded through links (S-19.12).
    pub(super) ollama: Option<Tag>,
    /// For a model given by a pinned link (S-18.37): the Gateway's own
    /// folder of its file, in use as a whole while it loads (S-19.38).
    pub(super) link_folder: Option<PathBuf>,
    /// For a model found in a scan folder: that folder, as placed, whose
    /// look found it (S-19.18).
    pub(super) scan_folder: Option<PathBuf>,
}

/// `path`'s file name without a final `.gguf` (any letter case).
pub(super) fn file_title(path: &str) -> String {
    let last = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match last.len().checked_sub(5) {
        Some(at)
            if last
                .get(at..)
                .is_some_and(|end| end.eq_ignore_ascii_case(".gguf")) =>
        {
            last.get(..at).unwrap_or_default().to_owned()
        }
        _ => last.to_owned(),
    }
}

/// `path` written one way, without asking the disk: `\` read as `/`,
/// repeated separators, `.` parts and trailing separators removed, `..`
/// taking away the part before it, and in lower case on Windows.
pub(super) fn normalised(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let start = if text.starts_with("//") {
        "//"
    } else if text.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                // A drive (`C:`) is never taken away.
                if parts.len() > 1 || parts.first().is_some_and(|first| !first.ends_with(':')) {
                    parts.pop();
                }
            }
            other => parts.push(other),
        }
    }
    let joined = format!("{start}{}", parts.join("/"));
    if cfg!(windows) {
        joined.to_lowercase()
    } else {
        joined
    }
}

/// A `[[local_model]]` entry as the library knows it; with `look`, its
/// files are looked for on disk (a download's copies also in the Hugging
/// Face cache `cache`, S-17.18), else it reads as not downloaded.
pub(super) fn entry(
    models_dir: &Path,
    cache: Option<&Path>,
    model: &LocalModel,
    look: bool,
) -> Known {
    let source = model.source.as_str();
    let mut known = Known {
        name: model.name.clone(),
        title: file_title(source),
        author: "local file".to_owned(),
        quant: "GGUF".to_owned(),
        repo: None,
        source_quant: None,
        files: None,
        size: 0,
        location: None,
        removable: false,
        added_by: "config",
        vision: false,
        context: model.context,
        ollama: None,
        link_folder: None,
        scan_folder: None,
    };
    if crate::download::link::is_link(source) {
        // Its file once downloaded (S-18.37), in the Gateway's own place
        // for it, where no link or junction is followed. Not removable: an
        // entry names it.
        known.link_folder = Some(crate::download::link::link_folder(models_dir, source));
        if look
            && let Some(file) = crate::download::link::own_copy(models_dir, source)
            && let Ok(meta) = std::fs::symlink_metadata(&file)
        {
            known.size = meta.len();
            known.location = Some("gateway");
            known.files = Some(vec![file]);
        }
        return known;
    }
    if is_location(source) || source.to_ascii_lowercase().ends_with(".gguf") {
        let file = PathBuf::from(source);
        // Another computer, or a drive letter with no device now (a network
        // drive not connected), is never looked at: not downloaded.
        let may_look = !crate::settings::is_network_path(source)
            && !super::browse::drives::without_device(&file);
        if look
            && may_look
            && let Ok(meta) = std::fs::metadata(&file)
            && meta.is_file()
        {
            known.size = meta.len();
            let inside = normalised(&file).starts_with(&format!("{}/", normalised(models_dir)));
            known.location = Some(if inside { "gateway" } else { "path" });
            known.files = Some(vec![file]);
        }
        return known;
    }
    let Ok(parsed) = pick::parse_source(source) else {
        known.title.clone_from(&model.name);
        return known;
    };
    known.title.clone_from(&parsed.repo);
    known.author.clone_from(&parsed.org);
    known.quant.clone_from(&parsed.quant);
    known.repo = Some(source.to_owned());
    known.source_quant = Some(parsed.quant.clone());
    let version = look
        .then(|| found::version(models_dir, cache, &parsed.org, &parsed.repo, &parsed.quant))
        .flatten();
    if let Some(version) = version {
        known.size = version.size;
        known.location = Some(location(&version));
        known.removable = !version.in_cache;
        known.vision = version.projector.is_some();
        known.files = Some(version.all_files());
    }
    known
}

/// Where a downloaded version is (S-19.14): `gateway`, or `hf_cache` when a
/// file is in the Hugging Face cache.
fn location(version: &Version) -> &'static str {
    if version.in_cache {
        "hf_cache"
    } else {
        "gateway"
    }
}

/// A downloaded version as the library knows it.
pub(super) fn download(version: &Version) -> Known {
    Known {
        name: version.name(),
        title: version.repo.clone(),
        author: version.org.clone(),
        quant: version.quant.clone(),
        repo: Some(version.name()),
        source_quant: Some(version.quant.clone()),
        files: Some(version.all_files()),
        size: version.size,
        location: Some(location(version)),
        // Only a version wholly in the models folder (S-19.14).
        removable: !version.in_cache,
        added_by: "download",
        vision: version.projector.is_some(),
        context: None,
        ollama: None,
        link_folder: None,
        scan_folder: None,
    }
}

/// A file put into the models folder by hand as the library knows it
/// (S-19.8, S-19.14): named by its file's full path.
pub(super) fn hand_put(model: &FolderModel) -> Known {
    let name = model.file.to_string_lossy().into_owned();
    Known {
        title: file_title(&name),
        name,
        author: "local file".to_owned(),
        quant: "GGUF".to_owned(),
        repo: None,
        source_quant: None,
        files: Some(model.all_files()),
        size: model.size,
        location: Some("gateway"),
        // S-19.43; false when it sits in a kept place (`remove::kept`).
        removable: true,
        added_by: "models_folder",
        vision: model.projector.is_some(),
        context: None,
        ollama: None,
        link_folder: None,
        scan_folder: None,
    }
}

/// The `[[local_model]]` entries, without looking at the disk.
pub(super) fn settings_only(models_dir: &Path, local_models: &[LocalModel]) -> Vec<Known> {
    local_models
        .iter()
        .map(|model| entry(models_dir, None, model, false))
        .collect()
}

/// Every local model, in the library's order, read from the disk now:
/// the `[[local_model]]` entries, then the models found on disk that S-19.3
/// lets in ([`super::disk`]), looked for in `models_dir` and `sources`.
pub(super) fn scan(
    models_dir: &Path,
    sources: &Sources,
    local_models: &[LocalModel],
) -> Vec<Known> {
    let mut known: Vec<Known> = local_models
        .iter()
        .map(|model| entry(models_dir, sources.cache.as_deref(), model, true))
        .collect();
    let found = super::disk::listed(
        &known,
        local_models,
        super::disk::found(models_dir, sources),
    );
    known.extend(found);
    super::disk::keep_held(models_dir, sources, &mut known);
    known
}
