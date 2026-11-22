//! S-19.13: Hermes' models, only ever read.
//!
//! Hermes' two models folders (`<root>/models` and `<home>/models`, worked
//! out in `startup/places/others.rs`) are looked at, the top level of each
//! only, entries in name order, at most [`ENTRIES`] looked at in each. A
//! `*.gguf` file (any letter case) counts as a model unless it is a
//! projector (`mmproj` in its name), a helper file (S-15.29) or a
//! calibration file (S-17.16), as `download::pick` judges them. A model split into several files (`<prefix>-NNNNN-of-NNNNN.gguf`)
//! appears once, as its first file, and only when all of its files are
//! there. Each is named by its file's full path (S-9.8); its title is the
//! file's name without `.gguf` and without the split suffix ([`title`]).
//!
//! A file link is judged before it is followed; folders are never entered
//! ([`super::folder::entries`]).

use std::path::Path;

use super::folder::{FolderModel, entries, files};
use crate::download::pick::is_model_file;

/// The most entries looked at in each Hermes folder (OVERNIGHT-DECISIONS.md
/// 346, the owner's answer to 261).
pub(crate) const ENTRIES: usize = 2_000;

/// The model in the Hermes folder `folder`, in name order.
pub(crate) fn models(folder: &Path) -> Vec<FolderModel> {
    let mut budget = ENTRIES;
    let names = files(&entries(folder, &mut budget));
    let size = |path: &Path| std::fs::metadata(path).map_or(0, |meta| meta.len());
    names
        .iter()
        .filter(|name| is_model_file(name))
        .filter_map(|name| {
            let parts = match split(name) {
                None => Vec::new(),
                Some((prefix, 1, total)) => (2..=total)
                    .map(|wanted| {
                        names
                            .iter()
                            .find(|other| split(other) == Some((prefix, wanted, total)))
                            .cloned()
                    })
                    .collect::<Option<Vec<String>>>()?,
                Some(_) => return None,
            };
            let file = folder.join(name);
            let parts: Vec<_> = parts.iter().map(|part| folder.join(part)).collect();
            let size = std::iter::once(&file)
                .chain(&parts)
                .fold(0u64, |sum, path| sum.saturating_add(size(path)));
            Some(FolderModel {
                file,
                parts,
                projector: None,
                size,
            })
        })
        .collect()
}

/// A split file name `<prefix>-NNNNN-of-NNNNN.gguf` (five digits each;
/// `-of-` and `.gguf` in any letter case): its prefix, part number and
/// count. A count of 0 is no split.
fn split(name: &str) -> Option<(&str, u32, u32)> {
    let digits = |text: &str| text.len() == 5 && text.bytes().all(|byte| byte.is_ascii_digit());
    let ending_at = name.len().checked_sub(5)?;
    let stem = name.get(..ending_at)?;
    if !name.get(ending_at..)?.eq_ignore_ascii_case(".gguf") {
        return None;
    }
    // Checked slices: a name may hold letters of several bytes.
    let at = |from_end: usize| stem.len().checked_sub(from_end);
    let count = stem.get(at(5)?..)?;
    let of = stem.get(at(9)?..at(5)?)?;
    let part = stem.get(at(14)?..at(9)?)?;
    let prefix = stem.get(..at(14)?)?.strip_suffix('-')?;
    let valid = of.eq_ignore_ascii_case("-of-") && digits(part) && digits(count);
    let total: u32 = count.parse().ok().filter(|total| valid && *total > 0)?;
    Some((prefix, part.parse().ok()?, total))
}

/// The title of the Hermes model file named `name`: without `.gguf` and
/// without a split suffix.
pub(crate) fn title(name: &str) -> String {
    let without = super::super::known::file_title(name);
    match split(&format!("{without}.gguf")) {
        Some((prefix, ..)) => prefix.to_owned(),
        None => without,
    }
}

#[cfg(test)]
#[path = "hermes-tests.rs"]
mod tests;
