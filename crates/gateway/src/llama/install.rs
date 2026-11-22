//! One install of a llama.cpp build into the program's own folder (S-13.4
//! to S-13.15, S-13.17), showing its progress (S-13.41).
//!
//! The steps, each logged as S-13.16 says: ask GitHub for the release (the
//! one asked for, else the latest, S-13.4), pick the build file for the
//! chosen backend (S-13.7, logging why an automatic choice stepped down),
//! download and check it and, for a CUDA build, NVIDIA's libraries file
//! (S-13.17); then unpack the build into the staging folder and the
//! libraries beside the program, in its own folder (OVERNIGHT-DECISIONS.md
//! 178); try it with `--version`, write the record there, and put it in
//! place. While the files download, the progress summary
//! says `Installing llama.cpp <tag> (<backend> build): <n>%`, and then
//! `Installing llama.cpp <tag>: <phase>`. A failure leaves the old install
//! as it was and removes the download and staging folders.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::choose::{Choice, Platform};
use super::fetch::{self, Wanted};
use super::github::{Asset, GitHub};
use super::pick;
use super::place::{self, Folders};
use super::record::{self, Record};
use super::unpack::{unpack, unpack_beside};
use crate::progress::{Progress, Summary};
use crate::system::hardware::Hardware;

/// The folder, inside the download folder, that NVIDIA's libraries file
/// goes into.
const RUNTIME_FOLDER: &str = "cudart";

/// What to install, and with what.
#[derive(Debug)]
pub(crate) struct Plan<'a> {
    /// GitHub, and the HTTP client.
    pub(crate) github: &'a GitHub,
    /// The install folder and its working folders.
    pub(crate) folders: &'a Folders,
    /// The release asked for, such as `b12503`; `None` for the latest
    /// (S-13.4).
    pub(crate) tag: Option<&'a str>,
    /// The backend chosen (S-13.6).
    pub(crate) choice: Choice,
    /// What the look at the hardware found (S-13.5).
    pub(crate) hardware: &'a Hardware,
    /// This computer's system and processor.
    pub(crate) platform: Platform,
    /// What the record keeps as `backend_choice` (S-13.19).
    pub(crate) backend_choice: &'a str,
    /// Where to show progress.
    pub(crate) progress: &'a Progress,
    /// How long the new build's `--version` may take (S-13.13).
    pub(crate) version_limit: Duration,
}

/// Installs as `plan` says; the installed program on success, the reason
/// otherwise. The progress summary is left as the last step set it.
pub(crate) async fn install(plan: &Plan<'_>) -> Result<PathBuf, String> {
    let installed = steps(plan).await;
    if installed.is_err() {
        let _ = fs::remove_dir_all(&plan.folders.download);
        let _ = fs::remove_dir_all(&plan.folders.staging);
    }
    installed
}

/// Bytes as decimal megabytes with one decimal, for people.
pub(crate) fn megabytes(bytes: u64) -> String {
    let tenths = (bytes + 50_000) / 100_000;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// The summary while downloading: `n` percent done.
pub(crate) fn downloading_text(tag: &str, backend: &str, percent: u64) -> String {
    format!("Installing llama.cpp {tag} ({backend} build): {percent}%")
}

/// The summary after the download, in `phase`.
pub(crate) fn phase_text(tag: &str, phase: &str) -> String {
    format!("Installing llama.cpp {tag}: {phase}")
}

/// The whole number percentage of `done` out of `total` (0 without a
/// total), at most 100.
pub(crate) fn percent(done: u64, total: u64) -> u64 {
    if total == 0 {
        0
    } else {
        u64::try_from(u128::from(done) * 100 / u128::from(total))
            .unwrap_or(100)
            .min(100)
    }
}

/// The published SHA-256 of `asset`, or S-13.11's refusal.
fn published_sha256(asset: &Asset) -> Result<String, String> {
    asset.sha256().ok_or_else(|| {
        format!(
            "no published SHA-256 for {}; not installing an unchecked build",
            asset.name
        )
    })
}

/// Puts back an interrupted install first (S-13.15); an error when that
/// fails, since installing now would remove the build waiting there.
fn repair_first(folders: &Folders) -> Result<(), String> {
    match place::repair(folders) {
        place::Repair::Nothing => Ok(()),
        place::Repair::Restored => {
            super::restored(folders);
            Ok(())
        }
        place::Repair::Failed(reason) => {
            super::not_restored(folders, &reason);
            Err(format!(
                "an earlier llama.cpp install in {} could not be put back ({reason}); not installing",
                folders.rollback.display()
            ))
        }
    }
}

/// The install's steps.
async fn steps(plan: &Plan<'_>) -> Result<PathBuf, String> {
    let folders = plan.folders;
    repair_first(folders)?;
    let release = plan.github.chosen_release(plan.tag).await?;
    let picked = pick::pick(&release, plan.choice, plan.hardware, plan.platform)?;
    if let Some(why) = &picked.step_down {
        tracing::info!("{why}");
    }
    let (tag, backend) = (release.tag_name.as_str(), picked.backend);
    // Every checksum is known before anything is downloaded (S-13.11).
    let sha256 = published_sha256(picked.build)?;
    let runtime_sha256 = picked.runtime.map(published_sha256).transpose()?;
    tracing::info!(
        "llama.cpp {tag} ({backend} build, {}, {} MB) into {}",
        picked.build.name,
        megabytes(picked.build.size),
        folders.install.display()
    );
    let busy = |text: String| plan.progress.set(Summary { busy: true, text });
    busy(downloading_text(tag, backend, 0));
    let total = picked.build.size + picked.runtime.map_or(0, |runtime| runtime.size);
    let archive = download(
        plan,
        (tag, backend),
        (picked.build, &sha256),
        (&folders.download, 0, total),
    )
    .await?;
    // NVIDIA's libraries file is downloaded and checked before anything
    // is unpacked (OVERNIGHT-DECISIONS.md 178), into a folder of its own
    // inside the download folder, which each download empties first.
    let runtime_archive = match (picked.runtime, &runtime_sha256) {
        (Some(runtime), Some(runtime_sha256)) => Some(
            download(
                plan,
                (tag, backend),
                (runtime, runtime_sha256),
                (
                    &folders.download.join(RUNTIME_FOLDER),
                    picked.build.size,
                    total,
                ),
            )
            .await?,
        ),
        _ => None,
    };
    let phase = |name: &str| {
        tracing::info!("{name}");
        busy(phase_text(tag, name));
    };
    phase("unpacking");
    unpack(&archive, &folders.staging)?;
    let program = place::program_in(&folders.staging).ok_or("the build has no llama-server")?;
    if let Some(runtime_archive) = runtime_archive {
        // Beside the program, in its own folder (S-13.17).
        let beside = program.parent().unwrap_or(&folders.staging);
        unpack_beside(&runtime_archive, beside)?;
    }
    let _ = fs::remove_dir_all(&folders.download);
    phase("trying the new llama-server");
    place::try_version(&program, plan.version_limit)?;
    let relative = program
        .strip_prefix(&folders.staging)
        .map_err(|error| error.to_string())?
        .to_path_buf();
    let record = Record {
        tag: tag.to_owned(),
        backend: backend.to_owned(),
        asset: picked.build.name.clone(),
        sha256,
        size_bytes: picked.build.size,
        binary: record::with_slashes(&relative),
        installed_at: record::utc_seconds(SystemTime::now())?,
        backend_choice: Some(plan.backend_choice.to_owned()),
        backend_choice_unavailable: false,
        runtime_asset: picked.runtime.map(|runtime| runtime.name.clone()),
        runtime_sha256,
    };
    record::write(&folders.staging, &record).map_err(|error| {
        format!(
            "cannot write the install record in {} ({error})",
            folders.staging.display()
        )
    })?;
    phase("switching to the new build");
    place::put_in_place(folders)?;
    let installed = folders.install.join(relative);
    tracing::info!("installed llama.cpp {tag} ({backend})");
    tracing::info!("installed: {}", installed.display());
    Ok(installed)
}

/// Downloads `file` (with its checksum) of release `tag` into `folder`
/// (emptied first), showing the progress of all the install's files:
/// `done` bytes before it, out of `total`.
async fn download(
    plan: &Plan<'_>,
    (tag, backend): (&str, &str),
    (file, sha256): (&Asset, &str),
    (folder, done, total): (&Path, u64, u64),
) -> Result<PathBuf, String> {
    tracing::info!("downloading {} ({} MB)", file.name, megabytes(file.size));
    let mut logged = percent(done, total) / 10;
    let mut on_progress = |now: u64, _: u64| {
        let percent = percent(done + now, total);
        plan.progress.set(Summary {
            busy: true,
            text: downloading_text(tag, backend, percent),
        });
        if percent / 10 > logged {
            logged = percent / 10;
            tracing::info!("downloading: {}%", logged * 10);
        }
    };
    let wanted = Wanted {
        tag,
        asset: file,
        sha256,
    };
    fetch::download(plan.github.client(), wanted, folder, &mut on_progress).await
}

#[cfg(test)]
#[path = "install-tests.rs"]
mod tests;
