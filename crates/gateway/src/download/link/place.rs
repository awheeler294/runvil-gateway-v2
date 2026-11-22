//! Where a pinned link's file goes (S-18.37, OVERNIGHT-DECISIONS.md 330):
//! `<models>/.runvil-links/<the first 16 hex digits of the link's
//! SHA-256>/<the link's file name>`, with its unfinished `.part` file and
//! `.part.pin` (the pin that file was begun for) beside it. Split from
//! [`super`] to keep each file under 500 lines.
//!
//! That place is the Gateway's own: the models folder's links are judged
//! as everywhere (S-2.18, S-2.19), and inside it no link or junction is
//! ever followed (`.runvil-links`, the link's folder, the file and its
//! companions), so nothing outside the models folder is read, written,
//! renamed or deleted through it.

use std::path::{Path, PathBuf};

use reqwest::Url;
use sha2::{Digest as _, Sha256};

use super::super::fetch::part_path;
use crate::library::disk::links::followable;

/// The folder inside the models folder that holds the links' files.
pub(crate) const FOLDER: &str = ".runvil-links";

/// A link's file name when its own is not a plain file name.
pub(crate) const FALLBACK_NAME: &str = "model.gguf";

/// `text` with each `%XX` turned into its byte; `None` when that is not
/// UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        if let (b'%', Some(decoded)) = (byte, hex) {
            out.push(decoded);
            at += 3;
        } else {
            out.push(byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Whether `stem` (a name before its first `.`, spaces after it removed) is
/// a Windows device name, any letter case: `CON`, `PRN`, `AUX`, `NUL`,
/// `CONIN$`, `CONOUT$`, and `COM` or `LPT` with a digit 1 to 9 or a
/// superscript ¹, ² or ³.
fn is_device(stem: &str) -> bool {
    let upper = stem.to_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|start| {
        upper.strip_prefix(start).is_some_and(|rest| {
            matches!(
                rest,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    numbered
        || matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
}

/// Whether `name` is a plain file name on every system: not empty, at most
/// 200 bytes, no separator, `:`, wildcard, quote or control character, not
/// starting with `.` (so never `..` or one of the Gateway's own `.runvil-`
/// files), not ending with `.` or a space, and not a Windows device name.
fn plain_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        && !is_device(stem)
}

/// The name of `link`'s file: its last path part, percent-decoded, when
/// that is a plain file name; else [`FALLBACK_NAME`].
pub(crate) fn file_name(link: &str) -> String {
    Url::parse(link)
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut parts| parts.next_back().map(str::to_owned))
        })
        .and_then(|last| percent_decoded(&last))
        .filter(|name| plain_name(name))
        .unwrap_or_else(|| FALLBACK_NAME.to_owned())
}

/// The folder of `link`'s file in `models_dir`: [`FOLDER`], then the first
/// 16 hex digits of the link's SHA-256.
pub(crate) fn link_folder(models_dir: &Path, link: &str) -> PathBuf {
    use std::fmt::Write as _;
    let hex =
        Sha256::digest(link.as_bytes())
            .iter()
            .take(8)
            .fold(String::new(), |mut text, byte| {
                let _ = write!(text, "{byte:02x}");
                text
            });
    models_dir.join(FOLDER).join(hex)
}

/// Where `link`'s file goes in `models_dir`: its [`link_folder`], then
/// [`file_name`].
pub(crate) fn place_of(models_dir: &Path, link: &str) -> PathBuf {
    link_folder(models_dir, link).join(file_name(link))
}

/// `<target>.part.pin`: the pin the unfinished file beside it was begun
/// for.
pub(crate) fn pin_path(target: &Path) -> PathBuf {
    let mut name = part_path(target).into_os_string();
    name.push(".pin");
    PathBuf::from(name)
}

/// Whether `path` is not a link or junction: nothing there counts; any
/// other answer than "not found" refuses.
fn not_a_link(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => !meta.file_type().is_symlink(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Whether the place of the file `target` in `models_dir` may be used: the
/// models folder's own links may be followed (S-2.18, S-2.19), and no part
/// from `.runvil-links` down to the file and its companions is a link or
/// junction.
pub(crate) fn plain_place(models_dir: &Path, target: &Path) -> bool {
    let Some(folder) = target.parent() else {
        return false;
    };
    followable(models_dir)
        && [
            models_dir.join(FOLDER),
            folder.to_path_buf(),
            target.to_path_buf(),
            part_path(target),
            pin_path(target),
        ]
        .iter()
        .all(|path| not_a_link(path))
}

/// `link`'s file in `models_dir`, when it is there in a plain place
/// ([`plain_place`]).
pub(crate) fn own_copy(models_dir: &Path, link: &str) -> Option<PathBuf> {
    let target = place_of(models_dir, link);
    let there = plain_place(models_dir, &target)
        && std::fs::symlink_metadata(&target).is_ok_and(|meta| meta.is_file());
    there.then_some(target)
}
