//! Measuring a cache folder, read only (S-19.35): its checks in the spec's
//! order, then a walk that never follows a link or junction and never
//! enters another app's private folder or link folder, nor the Gateway's
//! own folder of links to Ollama's files (R-56).
//!
//! Before any file call a folder is judged as 22h judges every place: from
//! its text (another computer or a device, a drive letter Windows' table
//! calls another computer's or gives no device, another app's private
//! folder), then by the drive table (`local`), then each link on the way by
//! its stored target. A folder failing that is never touched and counts as
//! not there. Nothing is created, written or deleted.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use crate::library::disk::links::{followable_where, plain};
use crate::settings::protected::{is_at_or_inside, is_private, never_walked};

/// The deepest a walk goes below a folder.
pub(crate) const DEPTH: usize = 64;

/// What judges a place before it is touched.
pub(crate) struct Judge<'a> {
    /// Whether a full path is on one of this computer's own drives, judged
    /// without touching it.
    pub(crate) local: &'a dyn Fn(&Path) -> bool,
    /// The Gateway's own folder of links to Ollama's files (R-56).
    pub(crate) links: &'a Path,
}

impl Judge<'_> {
    /// Whether `path` may be looked at: absolute, not in a folder walks
    /// never enter, on this computer's own drives, every link on the way
    /// judged by its stored target first.
    pub(crate) fn may_touch(&self, path: &Path) -> bool {
        path.is_absolute()
            && !never_walked(path, self.links)
            && (self.local)(path)
            && followable_where(path, self.local)
    }

    /// Whether `path` is a folder now, looked at only when it may be.
    pub(crate) fn is_folder(&self, path: &Path) -> bool {
        self.may_touch(path) && path.is_dir()
    }
}

/// A place as written, with the forms it is compared in: as written and,
/// when it is there, as the disk names it.
#[derive(Debug, Clone)]
pub(crate) struct Named {
    /// As written, for messages.
    pub(crate) shown: PathBuf,
    /// Its forms.
    forms: Vec<PathBuf>,
}

impl Named {
    /// `shown`, also as the disk names it when it may be looked at.
    pub(crate) fn new(shown: PathBuf, judge: &Judge<'_>) -> Self {
        let mut forms = vec![shown.clone()];
        if judge.may_touch(&shown)
            && let Some(real) = fs::canonicalize(&shown).ok().and_then(|real| plain(&real))
        {
            forms.push(real);
        }
        Self { shown, forms }
    }

    /// Whether `path` is this place.
    fn is(&self, path: &Path) -> bool {
        self.forms
            .iter()
            .any(|form| is_at_or_inside(path, form) && is_at_or_inside(form, path))
    }

    /// Whether `path` is inside this place, not the place itself.
    fn holds(&self, path: &Path) -> bool {
        !self.is(path) && self.forms.iter().any(|form| is_at_or_inside(path, form))
    }

    /// Whether this place is `folder` or inside it.
    fn within(&self, folder: &Path) -> bool {
        self.forms.iter().any(|form| is_at_or_inside(form, folder))
    }
}

/// What a folder is compared with (S-19.35).
#[derive(Debug, Clone, Default)]
pub(crate) struct Guard {
    /// The protected places, for other programs' and Hugging Face rows.
    pub(crate) protected: Vec<Named>,
    /// The home folder and the known Hugging Face homes, for the program's
    /// own rows.
    pub(crate) protected_for_own: Vec<Named>,
    /// The program's folders (S-2.16).
    pub(crate) program: Vec<Named>,
    /// The folders of the opt-in and pattern-limited rows: the row's key,
    /// the folder, and whether it is matplotlib's.
    pub(crate) held: Vec<(&'static str, Named, bool)>,
}

/// A folder judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Root {
    /// Never looked at, or not there: left out.
    Away,
    /// Refused by a check: whether it is a folder now (shown in `paths`),
    /// and the check's message.
    Blocked(bool, String),
    /// It passed every check: where it really leads.
    Folder(PathBuf),
}

/// Whether the resolved `path` is less than two folders deep.
fn too_close(path: &Path) -> bool {
    path.components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .count()
        < 2
}

/// `folder`, a folder of the row `key`, judged in S-19.35's order; `own`
/// for the program's own rows, checked only against the home folder and
/// the known Hugging Face homes.
pub(crate) fn judged(
    folder: &Path,
    key: &str,
    own: bool,
    guard: &Guard,
    judge: &Judge<'_>,
) -> Root {
    let p = folder.display();
    // Another app's private folder or link folder, from the text: left out.
    if is_private(folder) || never_walked(folder, judge.links) {
        return Root::Away;
    }
    if !folder.is_absolute() {
        return Root::Blocked(false, format!("Cache root is not an absolute path: {p}"));
    }
    // Another computer, a device, a drive with no device, a link on the
    // way that may not be followed: never touched.
    if !judge.may_touch(folder) {
        return Root::Away;
    }
    let meta = match fs::symlink_metadata(folder) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Root::Away,
        Err(_) => {
            return Root::Blocked(false, format!("Cache root cannot be resolved: {p}"));
        }
    };
    if meta.file_type().is_symlink() {
        // A folder now only when, its target judged above, it leads to one.
        return Root::Blocked(folder.is_dir(), format!("Cache root is a symlink: {p}"));
    }
    let shown = meta.is_dir();
    let Some(real) = fs::canonicalize(folder).ok().and_then(|real| plain(&real)) else {
        return Root::Blocked(shown, format!("Cache root cannot be resolved: {p}"));
    };
    if is_private(&real) || never_walked(&real, judge.links) || !(judge.local)(&real) {
        return Root::Away;
    }
    if too_close(&real) {
        return Root::Blocked(
            shown,
            format!("Cache root is too close to the filesystem root: {p}"),
        );
    }
    if !shown {
        return Root::Blocked(false, format!("Cache root is not a directory: {p}"));
    }
    match compared(folder, &real, key, own, guard) {
        Some(reason) => Root::Blocked(true, reason),
        None => Root::Folder(real),
    }
}

/// The last checks of S-19.35 for the folder `folder` of the row `key`,
/// leading to `real`: the message of the first that fails, if any. A
/// protected place; one inside it; for other programs' and Hugging Face
/// rows, inside one of the program's folders, or holding another opt-in or
/// pattern-limited row's folder.
fn compared(folder: &Path, real: &Path, key: &str, own: bool, guard: &Guard) -> Option<String> {
    let p = folder.display();
    let both = [folder, real];
    let protected = if own {
        &guard.protected_for_own
    } else {
        &guard.protected
    };
    if protected
        .iter()
        .any(|place| both.iter().any(|path| place.is(path)))
    {
        return Some(format!("Refusing to delete a protected location: {p}"));
    }
    if let Some(place) = protected
        .iter()
        .find(|place| both.iter().any(|path| place.within(path)))
    {
        return Some(format!(
            "Refusing to empty {p}: it contains the protected location {}",
            place.shown.display()
        ));
    }
    if own {
        return None;
    }
    if let Some(place) = guard
        .program
        .iter()
        .find(|place| both.iter().any(|path| place.holds(path)))
    {
        return Some(format!(
            "Refusing to empty {p}: it sits inside the protected folder {}",
            place.shown.display()
        ));
    }
    let held = guard
        .held
        .iter()
        .filter(|(other, ..)| *other != key)
        .find(|(_, place, _)| both.iter().any(|path| place.within(path)))?;
    Some(match held {
        (_, place, true) => format!(
            "Refusing to empty {p}: it holds the matplotlib cache {}",
            place.shown.display()
        ),
        (_, place, false) => format!(
            "Refusing to empty {p}: it holds the opt-in cache {}, which is only ever cleared when it is asked for by name",
            place.shown.display()
        ),
    })
}

/// What a walk counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Walked {
    /// The bytes of every file below.
    pub(crate) size: u64,
    /// The entries directly in the folder (that match the row's patterns).
    pub(crate) entries: u64,
    /// Whether it ended before its deadline.
    pub(crate) whole: bool,
}

/// Whether an entry named `name`, directly in matplotlib's folder, is
/// matplotlib's cache (S-19.33): `fontlist-*.json`, `tex.cache`, `ttfcache`.
pub(crate) fn matplotlib_entry(name: &str) -> bool {
    name == "tex.cache"
        || name == "ttfcache"
        || (name.starts_with("fontlist-")
            && Path::new(name)
                .extension()
                .is_some_and(|extension| extension == "json"))
}

/// Walks the folder `root` by `deadline`: with `patterns`, only matplotlib's
/// entries directly in it count. Links and junctions are counted as
/// entries but never followed; folders walks never enter (`links` is the
/// Gateway's own link folder) are left out; at most [`DEPTH`] folders down.
pub(crate) fn walk(root: &Path, patterns: bool, links: &Path, deadline: Instant) -> Walked {
    let mut walked = Walked {
        whole: true,
        ..Walked::default()
    };
    let mut pending: Vec<(PathBuf, usize)> = Vec::new();
    let Ok(top) = fs::read_dir(root) else {
        return walked;
    };
    // The time limit is looked at before every entry, not only between
    // folders: one folder can hold very many.
    for entry in top.flatten() {
        if Instant::now() >= deadline {
            walked.whole = false;
            return walked;
        }
        if patterns && !matplotlib_entry(&entry.file_name().to_string_lossy()) {
            continue;
        }
        if let Some(size) = counted(&entry, links, &mut pending, 1) {
            walked.entries += 1;
            walked.size = walked.size.saturating_add(size);
        }
    }
    while let Some((folder, depth)) = pending.pop() {
        let Ok(read) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in read.flatten() {
            if Instant::now() >= deadline {
                walked.whole = false;
                return walked;
            }
            if let Some(size) = counted(&entry, links, &mut pending, depth + 1) {
                walked.size = walked.size.saturating_add(size);
            }
        }
    }
    walked
}

/// The entry `entry`'s own size, `depth` folders below the walk's folder:
/// a file's length; 0 for a link or junction (never followed) and for a
/// folder, which is put in `pending` to be walked when not deeper than
/// [`DEPTH`]; `None` for a folder walks never enter.
fn counted(
    entry: &fs::DirEntry,
    links: &Path,
    pending: &mut Vec<(PathBuf, usize)>,
    depth: usize,
) -> Option<u64> {
    let Ok(kind) = entry.file_type() else {
        return Some(0);
    };
    let path = entry.path();
    if kind.is_symlink() {
        Some(0)
    } else if kind.is_dir() {
        if never_walked(&path, links) {
            return None;
        }
        if depth <= DEPTH {
            pending.push((path, depth));
        }
        Some(0)
    } else {
        Some(entry.metadata().map_or(0, |meta| meta.len()))
    }
}

/// Every entry directly in the folder `root` but links, junctions and
/// folders walks never enter: its name, path and size (a folder's being
/// its walk), by `deadline`.
pub(crate) fn entries(root: &Path, links: &Path, deadline: Instant) -> Listed {
    let Ok(read) = fs::read_dir(root) else {
        return (Vec::new(), true);
    };
    let mut found = Vec::new();
    for entry in read.flatten() {
        if Instant::now() >= deadline {
            return (found, false);
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_symlink() || (kind.is_dir() && never_walked(&path, links)) {
            continue;
        }
        let size = if kind.is_dir() {
            let walked = walk(&path, false, links, deadline);
            if !walked.whole {
                found.push((
                    entry.file_name().to_string_lossy().into_owned(),
                    path,
                    walked.size,
                ));
                return (found, false);
            }
            walked.size
        } else {
            entry.metadata().map_or(0, |meta| meta.len())
        };
        found.push((entry.file_name().to_string_lossy().into_owned(), path, size));
    }
    (found, true)
}

/// The entries directly in a folder (name, path, size), and whether they
/// were all measured before the deadline.
pub(crate) type Listed = (Vec<(String, PathBuf, u64)>, bool);

#[cfg(test)]
#[path = "measure-tests.rs"]
mod tests;
