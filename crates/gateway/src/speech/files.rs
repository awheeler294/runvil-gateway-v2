//! Getting the speech files (S-23.4): the speech runtime's builds
//! ([`builds`]) and which one this computer gets ([`choice`]); the runtime
//! zip, the voice-activity model and the speech models. Nothing goes into
//! the Hugging Face cache.
//!
//! - **The runtime** is unpacked into `<cache_dir>/whisper.cpp/b4938-<build>`.
//!   A folder with the mark of a whole unpack naming the build's pin, and
//!   the library at its root, is used without fetching anything. Otherwise
//!   the zip comes only from its build's own address, as a pinned link
//!   ([`crate::download::link::ensure`]) whose place is under
//!   `<cache_dir>/whisper.cpp`: resumed, retried, checked against its pin,
//!   and its `.part` file removed when a download fails the pin. It is
//!   unpacked into the folder, emptied first; the mark is written last, and
//!   the zip is then removed.
//! - **The voice-activity model** and **speech models named by a link** go
//!   into the models folder as pinned links. A Hugging Face link with no
//!   pin is checked against the SHA-256 Hugging Face publishes for it; any
//!   other link with no pin is refused.
//! - **A speech model on this computer** is used where it is, checked
//!   against its pin when it has one.

pub(crate) mod builds;
pub(crate) mod choice;

use std::fs;
use std::path::{Path, PathBuf};

use reqwest::Url;

use crate::download::hub::Hub;
use crate::download::{link, list};
use crate::llama::unpack::unpack;
use crate::settings::speech::SpeechModel;
use builds::{Build, RELEASE};

/// The voice-activity model (S-23.4).
pub(crate) const VOICE_ACTIVITY: &str =
    "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v6.2.0.bin";

/// The voice-activity model's SHA-256 (S-23.4).
pub(crate) const VOICE_ACTIVITY_SHA256: &str =
    "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987";

/// The mark of a whole unpack, written last, holding the zip's pin.
const MARK: &str = ".runvil-unpacked";

/// Makes sure `build`'s runtime, unpacked from its zip checked against
/// `pin`, is in `whisper_dir`; the path of its library. A folder already
/// unpacked for `pin` is used without fetching anything; otherwise the zip
/// is fetched through `hub` (resumed when begun), checked, unpacked and
/// removed. `progress` and `cancelled` as [`link::ensure`] takes them.
pub(crate) async fn runtime(
    hub: &Hub,
    whisper_dir: &Path,
    (build, pin): (&Build, &str),
    progress: &mut dyn FnMut(u64, u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    let folder = whisper_dir.join(format!("{RELEASE}-{}", build.name));
    if let Some(library) = unpacked(&folder, build.library, pin) {
        return Ok(library);
    }
    let address = build.address();
    let pinned = link::Pinned {
        link: &address,
        pin,
    };
    let from = link::fetch_address(&address)?;
    let zip = link::ensure(hub, whisper_dir, pinned, &from, progress, cancelled).await?;
    unpack_checked(&zip, &folder, pin)?;
    unpacked(&folder, build.library, pin)
        .ok_or_else(|| format!("{} has no {}", zip_name(&zip), build.library))
}

/// The zip's file name, for messages.
fn zip_name(zip: &Path) -> String {
    zip.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Makes sure the voice-activity model, checked against `pin`, is in
/// `models_dir`; its path.
pub(crate) async fn voice_activity(
    hub: &Hub,
    models_dir: &Path,
    pin: &str,
    progress: &mut dyn FnMut(u64, u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    let pinned = link::Pinned {
        link: VOICE_ACTIVITY,
        pin,
    };
    let from = link::fetch_address(VOICE_ACTIVITY)?;
    link::ensure(hub, models_dir, pinned, &from, progress, cancelled).await
}

/// The file of the speech model `model`: a link's in `models_dir`,
/// fetched through `hub` when needed, or a file on this computer where it
/// is.
pub(crate) async fn model(
    hub: &Hub,
    models_dir: &Path,
    model: &SpeechModel,
    progress: &mut dyn FnMut(u64, u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    if !link::is_link(&model.source) {
        let file = PathBuf::from(&model.source);
        match &model.sha256 {
            Some(pin) => link::check_path(&file, &model.source, pin, cancelled)?,
            None if file.is_file() => {}
            None => return Err(format!("source ({}): Path does not exist", model.source)),
        }
        return Ok(file);
    }
    let pin = match &model.sha256 {
        Some(pin) => pin.clone(),
        None => published(hub, model).await?,
    };
    let pinned = link::Pinned {
        link: &model.source,
        pin: &pin,
    };
    let from = link::fetch_address(&model.source)?;
    link::ensure(hub, models_dir, pinned, &from, progress, cancelled).await
}

/// The SHA-256 Hugging Face publishes for the unpinned link of `model`;
/// a link elsewhere is refused.
async fn published(hub: &Hub, model: &SpeechModel) -> Result<String, String> {
    let (org, repo, path) = hub_file(&model.source).ok_or_else(|| {
        format!(
            "stt_model \"{}\": an https source needs a sha256 pin",
            model.name
        )
    })?;
    let name = format!("{org}/{repo}");
    let files = list::list(hub, &org, &repo)
        .await
        .map_err(|error| error.text(&name, hub.advice()))?;
    files
        .into_iter()
        .find(|file| file.path == path)
        .and_then(|file| file.sha256)
        .ok_or_else(|| format!("Hugging Face publishes no sha256 for {path} in {name}"))
}

/// `org`, `repo` and the file's path of a link to a file of a Hugging Face
/// model on its main branch (`https://huggingface.co/<org>/<repo>/resolve/main/<path>`).
pub(crate) fn hub_file(link: &str) -> Option<(String, String, String)> {
    let url = Url::parse(link).ok()?;
    let plain = url.scheme() == "https"
        && url.host_str() == Some("huggingface.co")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    if !plain {
        return None;
    }
    let parts: Vec<&str> = url.path_segments()?.collect();
    let [org, repo, "resolve", "main", rest @ ..] = parts.as_slice() else {
        return None;
    };
    if rest.is_empty() || rest.iter().any(|part| part.is_empty()) {
        return None;
    }
    Some(((*org).to_owned(), (*repo).to_owned(), rest.join("/")))
}

/// Unpacks `zip`, checked against `pin`, into `folder`, emptied first;
/// the mark naming `pin` is written last, then the zip and its place are
/// removed, so its bytes are not kept twice.
pub(crate) fn unpack_checked(zip: &Path, folder: &Path, pin: &str) -> Result<(), String> {
    unpack(zip, folder)?;
    let mark = folder.join(MARK);
    fs::write(&mark, pin).map_err(|error| format!("saving {}: {error}", mark.display()))?;
    if let Err(error) = fs::remove_file(zip) {
        tracing::warn!("cannot remove {} ({error})", zip.display());
    }
    // Its own place, empty now; left alone if anything else is there.
    if let Some(place) = zip.parent() {
        let _ = fs::remove_dir(place);
    }
    Ok(())
}

/// The library `library` of the build unpacked in `folder`, when the
/// folder has the mark of a whole unpack for `pin` and the library at its
/// root, where every build's zip has it.
pub(crate) fn unpacked(folder: &Path, library: &str, pin: &str) -> Option<PathBuf> {
    let marked = fs::read_to_string(folder.join(MARK))
        .is_ok_and(|mark| mark.trim().eq_ignore_ascii_case(pin));
    let library = folder.join(library);
    let there = fs::symlink_metadata(&library).is_ok_and(|meta| meta.is_file());
    (marked && there).then_some(library)
}

#[cfg(test)]
#[path = "files-tests.rs"]
mod tests;
