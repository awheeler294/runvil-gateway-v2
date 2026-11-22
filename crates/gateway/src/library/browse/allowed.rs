//! The folder browser's allowed places (S-19.21) and its suggestions
//! (S-19.23).
//!
//! **Allowed places**, as the disk names them, those that are folders: the
//! home folder; Windows' drive roots that answer within 2 seconds, all
//! probed at once ([`drive_roots`]); `~/.cache/huggingface/hub`; the scan
//! folders; the well-known folders (LM Studio's, Ollama's and Hermes',
//! `~/.cache/huggingface/hub`, `~/models`, `~/Models`); and the Hugging Face
//! cache in use. **Suggestions** are the same, without the cache in use and
//! without system folders (S-2.19), each once.
//!
//! A place is looked at only when its text names no other computer or
//! device (S-2.18) and no other app's private folder or link folder
//! (S-2.19, R-56), it is on one of this computer's own drives
//! ([`super::drives`]), and every link on the way to it may be followed;
//! where it really leads is judged again. Drive roots are the fixed drives
//! only: a network drive is never opened, and a removable or CD drive is
//! never probed. Test builds list no drive roots (PLAN-22.md question 2);
//! drive roots are tested here with a made-up table of drives
//! (OVERNIGHT-DECISIONS.md 346).
//! A bare `/` allows only itself.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use super::Setup;
use super::drives::{Kind, Table, classify};
use crate::library::disk::links::{followable_where, plain};
use crate::library::disk::lmstudio::downloads_folder;
use crate::settings::is_network_path;
use crate::settings::protected::{is_at_or_inside, is_private, never_walked, system_folder};

/// How long a drive root has to answer.
pub(crate) const PROBE: Duration = Duration::from_secs(2);

/// The drive roots being probed now, by any request.
static PROBING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// [`PROBING`], also after a panic elsewhere.
fn probing() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    PROBING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The allowed places and the suggestions, as the disk names them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Places {
    /// Every allowed place.
    pub(crate) allowed: Vec<PathBuf>,
    /// The suggestions, in S-19.23's order.
    pub(crate) suggestions: Vec<PathBuf>,
}

/// The roots of the fixed drives in `table` that can be listed within
/// [`PROBE`], all probed at once, in letter order. A drive that is not
/// fixed is never probed; a network drive's type is not even asked
/// ([`classify`]). A root whose earlier probe has not ended is left out
/// and not probed again, so a hung drive holds one thread, not one per
/// request.
pub(crate) fn drive_roots(table: &Arc<dyn Table>) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = table
        .letters()
        .into_iter()
        .filter(|letter| classify(table.as_ref(), *letter) == Kind::Fixed)
        .map(|letter| table.root(letter))
        .collect();
    let (send, receive) = mpsc::channel();
    for (at, root) in roots.iter().enumerate() {
        // A root whose earlier probe still runs is not probed again: it is
        // left out until that probe ends.
        if !probing().insert(root.clone()) {
            continue;
        }
        let (table, owned, send) = (Arc::clone(table), root.clone(), send.clone());
        let started = std::thread::Builder::new()
            .name("drive-probe".to_owned())
            .spawn(move || {
                let answers = table.answers(&owned);
                probing().remove(&owned);
                // The answer may come after it is no longer waited for.
                let _ = send.send((at, answers));
            });
        if let Err(error) = started {
            probing().remove(root);
            tracing::warn!("a drive root could not be probed: {error}");
        }
    }
    drop(send);
    let deadline = Instant::now() + PROBE;
    let mut answered = vec![false; roots.len()];
    while let Ok((at, answers)) =
        receive.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        if let Some(slot) = answered.get_mut(at) {
            *slot = answers;
        }
    }
    roots
        .into_iter()
        .zip(answered)
        .filter_map(|(root, answers)| answers.then_some(root))
        .collect()
}

/// Where the folder `path` really leads, as the disk names it, when it may
/// be looked at (see the module's notes) and is a folder.
pub(crate) fn real_folder(setup: &Setup, path: &Path) -> Option<PathBuf> {
    let links = &setup.apps.links;
    let refused = |path: &Path| {
        is_network_path(&path.to_string_lossy()) || is_private(path) || never_walked(path, links)
    };
    if path.as_os_str().is_empty() || refused(path) {
        return None;
    }
    if !followable_where(path, &|place| setup.local(place)) {
        return None;
    }
    let real = plain(&std::fs::canonicalize(path).ok()?)?;
    (!refused(&real) && setup.local(&real) && real.is_dir()).then_some(real)
}

/// Whether `a` and `b` are the same place (letter case ignored on Windows).
pub(crate) fn same(a: &Path, b: &Path) -> bool {
    is_at_or_inside(a, b) && is_at_or_inside(b, a)
}

/// Whether `place` is a bare `/`.
fn bare_root(place: &Path) -> bool {
    let mut parts = place.components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::RootDir), None)
    )
}

/// Whether `path` is an allowed place of `allowed` or inside one; a bare
/// `/` allows only itself.
pub(crate) fn inside(path: &Path, allowed: &[PathBuf]) -> bool {
    allowed.iter().any(|place| {
        if bare_root(place) {
            same(path, place)
        } else {
            is_at_or_inside(path, place)
        }
    })
}

/// `path`, which does not exist, as the disk would name it: its nearest
/// folder above that exists and may be looked at, as the disk names it,
/// with the rest added; else `path` as it is.
pub(crate) fn as_disk_names(path: &Path, local: &dyn Fn(&Path) -> bool) -> PathBuf {
    for above in path.ancestors().skip(1) {
        if !followable_where(above, local) || !above.exists() {
            continue;
        }
        let real = std::fs::canonicalize(above)
            .ok()
            .and_then(|real| plain(&real));
        if let (Some(real), Ok(rest)) = (real, path.strip_prefix(above)) {
            return real.join(rest);
        }
        break;
    }
    path.to_path_buf()
}

/// LM Studio's, Ollama's and Hermes' folders, `~/.cache/huggingface/hub`,
/// `~/models` and `~/Models` (S-19.21's well-known folders).
fn well_known(setup: &Setup) -> Vec<PathBuf> {
    let apps = &setup.apps;
    let home = &setup.folders.home;
    let mut folders: Vec<PathBuf> = apps
        .lm_studio_settings
        .iter()
        .filter_map(|settings| downloads_folder(settings))
        .collect();
    folders.extend(apps.lm_studio.iter().cloned());
    folders.extend(apps.ollama.iter().cloned());
    folders.extend(apps.hermes.iter().cloned());
    folders.push(home.join(".cache").join("huggingface").join("hub"));
    folders.push(home.join("models"));
    folders.push(home.join("Models"));
    folders
}

/// The allowed places and suggestions of `setup`, the system's variables
/// read through `var`.
pub(crate) fn places(setup: &Setup, var: &dyn Fn(&str) -> Option<OsString>) -> Places {
    let home = &setup.folders.home;
    let mut places = Places::default();
    let mut add = |real: PathBuf, suggested: bool| {
        if suggested
            && system_folder(&real, var).is_none()
            && !places.suggestions.iter().any(|known| same(known, &real))
        {
            places.suggestions.push(real.clone());
        }
        if !places.allowed.iter().any(|known| same(known, &real)) {
            places.allowed.push(real);
        }
    };
    if let Some(real) = real_folder(setup, home) {
        add(real, true);
    }
    if setup.folders.list_drives {
        for root in drive_roots(&setup.folders.drives) {
            add(root, true);
        }
    }
    let hub = home.join(".cache").join("huggingface").join("hub");
    let listed = std::iter::once(hub)
        .chain(setup.scan.iter().cloned())
        .chain(well_known(setup));
    for path in listed {
        if let Some(real) = real_folder(setup, &path) {
            add(real, true);
        }
    }
    if let Some(real) = setup
        .cache
        .as_deref()
        .and_then(|cache| real_folder(setup, cache))
    {
        add(real, false);
    }
    places
}

#[cfg(test)]
#[path = "allowed-tests.rs"]
pub(crate) mod tests;
