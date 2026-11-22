//! Files named by an `https` link with a `sha256` pin (S-18.37), and files
//! on this computer checked against a pin before each load.
//!
//! A link's file goes into the models folder, one place per link
//! ([`place`]): `<models>/.runvil-links/<16 hex>/<the link's file name>`
//! (OVERNIGHT-DECISIONS.md 330), so two links whose files share a name
//! never collide and an unfinished file begun from another link is never
//! resumed. No link or junction inside that place is ever followed.
//!
//! On a load, one fetch of a place runs at a time (two entries may name one
//! link): a later one waits, then uses the checked copy. A copy already
//! there is used as long as it matches its pin; one that no longer does, or
//! none, is fetched over plain HTTP with the resume, retries and checks of
//! other downloads ([`super::fetch`], S-18.3 to S-18.5), its size taken from
//! the answer, never through Xet. An unfinished file is resumed only when it
//! was begun for the same pin (kept in `<file>.part.pin`); otherwise it
//! starts over. A file that fails its pin is never used, and only the
//! `.part` file the download wrote is deleted. An unload stops a check of
//! a copy or of a pinned file between two 1 MiB reads (S-18.2). The request
//! goes through [`Hub`], so the Hugging Face token is sent only to the
//! Hugging Face address (S-17.4), with its time limits (15 seconds to
//! connect, 60 for each read, S-18.1).
//!
//! Only `https` links are fetched (the settings refuse others, S-18.37, and
//! the fetch checks again), and in the real Gateway a redirect is followed
//! only to an `https` address. Test builds fetch a link only from the
//! loopback address in `RUNVIL_GATEWAY_TEST_LINK_ORIGIN` (R-49), keeping its
//! path, and follow redirects only on this computer, so a test never
//! reaches the internet; the real Gateway never reads that variable.

mod place;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use reqwest::Url;

use super::fetch::{self, Job, Origin, part_path, sha256_unless};
use super::hub::{Hub, Redirects, on_loopback};
use crate::library::browse::drives::without_device;
use crate::library::disk::links::followable;
use crate::llama::server::CANCELLED;
use crate::settings::protected::private_problem;
use crate::settings::{is_network_path, network_path_problem};
pub(crate) use place::{file_name, link_folder, own_copy, pin_path, place_of};

/// The test-only setting naming the stand-in for every link's host (R-49).
pub(crate) const ORIGIN_VARIABLE: &str = "RUNVIL_GATEWAY_TEST_LINK_ORIGIN";

/// Where a link is fetched from, and which redirects it follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Address {
    /// The address asked.
    pub(crate) url: String,
    /// The redirects followed.
    pub(crate) redirects: Redirects,
}

/// A link and the pin its file is checked against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pinned<'a> {
    /// The `https` link.
    pub(crate) link: &'a str,
    /// Its `sha256`: 64 hexadecimal digits, any letter case.
    pub(crate) pin: &'a str,
}

/// Whether `source` is a link (`https://` or `http://`, any letter case)
/// rather than a file or a Hugging Face model.
pub(crate) fn is_link(source: &str) -> bool {
    let starts = |start: &str| {
        source
            .get(..start.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(start))
    };
    starts("https://") || starts("http://")
}

/// The refusal of a test build without a usable stand-in.
fn no_stand_in() -> String {
    format!("test builds fetch a link only from the loopback address in {ORIGIN_VARIABLE}")
}

/// Whether `origin` is an address on this computer with no path beyond
/// `/`, no query and no user.
fn stand_in(origin: &Url) -> bool {
    on_loopback(origin)
        && origin.path() == "/"
        && origin.query().is_none()
        && origin.username().is_empty()
        && origin.password().is_none()
}

/// Where `link` is fetched from. The real Gateway: the link itself, only
/// when it is `https`, following redirects only to `https`. A test build
/// (`test_build`): the stand-in `origin` with the link's path and query,
/// following redirects only on this computer, and nothing when `origin` is
/// not an address on this computer.
pub(crate) fn address(
    link: &str,
    origin: Option<&str>,
    test_build: bool,
) -> Result<Address, String> {
    if !test_build {
        let https = Url::parse(link).is_ok_and(|url| url.scheme() == "https");
        if !https {
            return Err(format!(
                "{link} is not an https link; only https links with a sha256 pin may be downloaded"
            ));
        }
        return Ok(Address {
            url: link.to_owned(),
            redirects: Redirects::HttpsOnly,
        });
    }
    let origin = origin
        .and_then(|origin| Url::parse(origin.trim()).ok())
        .filter(stand_in)
        .ok_or_else(no_stand_in)?;
    let link = Url::parse(link).map_err(|error| format!("{link} is not an address ({error})"))?;
    let base = origin.as_str().trim_end_matches('/');
    let url = match link.query() {
        Some(query) => format!("{base}{}?{query}", link.path()),
        None => format!("{base}{}", link.path()),
    };
    Ok(Address {
        url,
        redirects: Redirects::Loopback,
    })
}

/// Where this build fetches `link` from ([`address`]); only a test build
/// reads [`ORIGIN_VARIABLE`].
pub(crate) fn fetch_address(link: &str) -> Result<Address, String> {
    #[cfg(debug_assertions)]
    let origin = std::env::var(ORIGIN_VARIABLE).ok();
    #[cfg(not(debug_assertions))]
    let origin: Option<String> = None;
    address(link, origin.as_deref(), cfg!(debug_assertions))
}

/// The lock of the place `target`: one fetch of it at a time.
fn place_lock(target: &Path) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(target.to_path_buf()).or_default())
}

/// Whether the file at `file` matches `pin`, asking `cancelled` between
/// reads: [`CANCELLED`] as soon as it says yes.
fn matches(file: &Path, pin: &str, cancelled: &dyn Fn() -> bool) -> Result<bool, String> {
    match sha256_unless(file, cancelled) {
        Ok(Some(found)) => Ok(found.eq_ignore_ascii_case(pin)),
        Ok(None) => Err(CANCELLED.to_owned()),
        Err(error) => Err(format!("reading {}: {error}", file.display())),
    }
}

/// The refusal of a place that may not be used.
fn refused_place(target: &Path) -> String {
    private_problem("the link's file", &target.to_string_lossy())
}

/// Removes an unfinished file of `target` begun for a pin other than `pin`
/// (or for an unknown one), then records `pin` for the download about to
/// run.
fn start_for_pin(target: &Path, pin: &str) -> Result<(), String> {
    let part = part_path(target);
    let begun = std::fs::read_to_string(pin_path(target)).ok();
    let same = begun.is_some_and(|begun| begun.trim().eq_ignore_ascii_case(pin));
    if !same && std::fs::symlink_metadata(&part).is_ok() {
        std::fs::remove_file(&part)
            .map_err(|error| format!("saving {}: {error}", part.display()))?;
    }
    std::fs::write(pin_path(target), pin)
        .map_err(|error| format!("saving {}: {error}", pin_path(target).display()))
}

/// Makes sure the file of `pinned` is in `models_dir`, fetched from
/// `address` through `hub` when no copy matches its pin, telling `progress`
/// the bytes on the computer and the size once known; `cancelled` says
/// whether an unload cancelled the load. The file's path.
pub(crate) async fn ensure(
    hub: &Hub,
    models_dir: &Path,
    pinned: Pinned<'_>,
    address: &Address,
    progress: &mut dyn FnMut(u64, u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    let target = place_of(models_dir, pinned.link);
    let shown = file_name(pinned.link);
    let lock = place_lock(&target);
    let _held = lock.lock().await;
    if !place::plain_place(models_dir, &target) {
        return Err(refused_place(&target));
    }
    if let Ok(meta) = std::fs::symlink_metadata(&target)
        && meta.is_file()
    {
        if matches(&target, pinned.pin, cancelled)? {
            progress(meta.len(), meta.len());
            return Ok(target);
        }
        tracing::warn!(
            "{}: the copy no longer matches its sha256 pin; it is fetched again",
            target.display()
        );
    }
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("saving {}: {error}", folder.display()))?;
    }
    // Made just now: judged again before anything is written there.
    if !place::plain_place(models_dir, &target) {
        return Err(refused_place(&target));
    }
    start_for_pin(&target, pinned.pin)?;
    let host = Url::parse(pinned.link)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    let job = Job {
        url: &address.url,
        target: &target,
        shown: &shown,
        size: None,
        sha256: Some(pinned.pin),
        origin: Origin::Link { host: &host },
        redirects: address.redirects,
    };
    let fetched = fetch::fetch_job(
        hub,
        job,
        &mut |have, size| {
            if let Some(size) = size {
                progress(have, size);
            }
        },
        &|| true,
    )
    .await;
    // Placed, or discarded by its check: the pin goes with the `.part` file.
    if std::fs::symlink_metadata(part_path(&target)).is_err() {
        let _ = std::fs::remove_file(pin_path(&target));
    }
    fetched.map(|()| target)
}

/// Checks the file `file`, written `shown` in the settings, against `pin`
/// before a load (S-18.37), asking `cancelled` between reads ([`CANCELLED`]
/// as soon as it says yes). A path on another computer or a device, a
/// drive letter with no device now, or a link on the way that may not be
/// followed is refused before anything is opened.
pub(crate) fn check_path(
    file: &Path,
    shown: &str,
    pin: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    if is_network_path(shown) || is_network_path(&file.to_string_lossy()) {
        return Err(network_path_problem("source", Path::new(shown)));
    }
    if without_device(file) {
        return Err(format!("source ({shown}): Path does not exist"));
    }
    if !followable(file) {
        return Err(private_problem("source", shown));
    }
    match sha256_unless(file, cancelled) {
        Ok(Some(found)) if found.eq_ignore_ascii_case(pin) => Ok(()),
        Ok(Some(_)) => Err(format!("{shown} does not match its sha256 pin")),
        Ok(None) => Err(CANCELLED.to_owned()),
        Err(error) => Err(format!("reading {shown}: {error}")),
    }
}

#[cfg(test)]
#[path = "link-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "link-more-tests.rs"]
mod more_tests;
