//! One install of the pinned llama.cpp build into the program's own folder
//! (S-13.11 to S-13.15), showing its progress (S-13.41).
//!
//! The steps, each logged as S-13.16 says: ask GitHub for the release, pick
//! the build file, download and check it, unpack it into the staging
//! folder, try it with `--version`, write the record there, and put it in
//! place. While the build downloads, the progress summary says
//! `Installing llama.cpp <tag> (<backend> build): <n>%`, and then
//! `Installing llama.cpp <tag>: <phase>`. A failure leaves the old install
//! as it was and removes the download and staging folders.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::fetch::{self, Wanted};
use super::github::{GitHub, pick};
use super::place::{self, Folders};
use super::record::{self, Record};
use super::unpack::unpack;
use crate::progress::{Progress, Summary};

/// What to install, and with what.
#[derive(Debug)]
pub(crate) struct Plan<'a> {
    /// GitHub, and the HTTP client.
    pub(crate) github: &'a GitHub,
    /// The install folder and its working folders.
    pub(crate) folders: &'a Folders,
    /// The release, such as `b12503`.
    pub(crate) tag: &'a str,
    /// The backend, such as `vulkan`.
    pub(crate) backend: &'a str,
    /// The `<system>` part of the build file's name for this computer, or
    /// `None` when the release has no build for it (S-13.7).
    pub(crate) system: Option<&'a str>,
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

/// The install's steps.
async fn steps(plan: &Plan<'_>) -> Result<PathBuf, String> {
    let (tag, backend, folders) = (plan.tag, plan.backend, plan.folders);
    match place::repair(folders) {
        place::Repair::Nothing => {}
        place::Repair::Restored => super::restored(folders),
        place::Repair::Failed(reason) => {
            super::not_restored(folders, &reason);
            // Nothing else changes (S-13.15): installing now would remove
            // the earlier build waiting in the rollback folder.
            return Err(format!(
                "an earlier llama.cpp install in {} could not be put back ({reason}); not installing",
                folders.rollback.display()
            ));
        }
    }
    let release = plan.github.release(tag).await?;
    let asset = plan
        .system
        .and_then(|system| pick(&release, system))
        .ok_or_else(|| {
            format!(
                "no {backend} build of llama.cpp is published for this computer ({} {}) in release {tag}",
                std::env::consts::OS,
                std::env::consts::ARCH
            )
        })?;
    let sha256 = asset.sha256().ok_or_else(|| {
        format!(
            "no published SHA-256 for {}; not installing an unchecked build",
            asset.name
        )
    })?;
    let size = megabytes(asset.size);
    tracing::info!(
        "llama.cpp {tag} ({backend} build, {}, {size} MB) into {}",
        asset.name,
        folders.install.display()
    );
    let busy = |text: String| plan.progress.set(Summary { busy: true, text });
    busy(downloading_text(tag, backend, 0));
    tracing::info!("downloading {} ({size} MB)", asset.name);
    let mut logged = 0;
    let mut on_progress = |done: u64, total: u64| {
        let percent = percent(done, total);
        busy(downloading_text(tag, backend, percent));
        if percent / 10 > logged {
            logged = percent / 10;
            tracing::info!("downloading: {}%", logged * 10);
        }
    };
    let wanted = Wanted {
        tag,
        asset,
        sha256: &sha256,
    };
    let archive = fetch::download(
        plan.github.client(),
        wanted,
        &folders.download,
        &mut on_progress,
    )
    .await?;
    let phase = |name: &str| {
        tracing::info!("{name}");
        busy(phase_text(tag, name));
    };
    phase("unpacking");
    unpack(&archive, &folders.staging)?;
    let _ = fs::remove_dir_all(&folders.download);
    phase("trying the new llama-server");
    let program = place::program_in(&folders.staging).ok_or("the build has no llama-server")?;
    place::try_version(&program, plan.version_limit)?;
    let relative = program
        .strip_prefix(&folders.staging)
        .map_err(|error| error.to_string())?
        .to_path_buf();
    let record = Record {
        tag: tag.to_owned(),
        backend: backend.to_owned(),
        asset: asset.name.clone(),
        sha256,
        size_bytes: asset.size,
        binary: record::with_slashes(&relative),
        installed_at: record::utc_seconds(SystemTime::now())?,
        backend_choice: Some(plan.backend_choice.to_owned()),
        backend_choice_unavailable: false,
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use super::{Plan, downloading_text, install, megabytes, percent, phase_text};
    use crate::llama::github::GitHub;
    use crate::llama::place::Folders;
    use crate::llama::record::RECORD_FILE;
    use crate::llama::scratch::Scratch;
    use crate::progress::Progress;

    const RECORD: &str = r#"{"tag":"b1","backend":"vulkan","asset":"a.zip","sha256":"00","size_bytes":1,"binary":"llama-server.exe","installed_at":"2026-11-18T08:00:00Z"}"#;

    /// Runs an install into `folders` with GitHub out of reach.
    async fn install_into(folders: &Folders) -> Result<std::path::PathBuf, String> {
        let github = GitHub::new(Some("http://127.0.0.1:0"), None).unwrap();
        let progress = Progress::new();
        let plan = Plan {
            github: &github,
            folders,
            tag: "b12503",
            backend: "vulkan",
            system: Some("win-vulkan-x64"),
            backend_choice: "auto",
            progress: &progress,
            version_limit: Duration::from_secs(5),
        };
        install(&plan).await
    }

    fn folders(root: &Path, install: &Path) -> Folders {
        Folders {
            install: install.to_path_buf(),
            download: root.join("llama.cpp.download"),
            staging: root.join("llama.cpp.staging"),
            rollback: root.join("llama.cpp.rollback"),
        }
    }

    #[tokio::test]
    async fn s13_15_the_repair_runs_before_every_install() {
        let dir = Scratch::new("repair-first");
        let folders = folders(dir.path(), &dir.join("llama.cpp"));
        fs::create_dir(&folders.rollback).unwrap();
        fs::write(folders.rollback.join(RECORD_FILE), RECORD).unwrap();
        let error = install_into(&folders).await.unwrap_err();
        assert!(error.starts_with("cannot reach GitHub"), "{error}");
        assert!(folders.install.join(RECORD_FILE).is_file());
        assert!(!folders.rollback.exists());
    }

    #[tokio::test]
    async fn s13_15_an_install_stops_when_the_repair_fails_and_keeps_the_rollback() {
        let dir = Scratch::new("repair-fails");
        // The install folder's parent is missing, so the rename back fails.
        let folders = folders(dir.path(), &dir.join("missing").join("llama.cpp"));
        fs::create_dir(&folders.rollback).unwrap();
        fs::write(folders.rollback.join(RECORD_FILE), RECORD).unwrap();
        let error = install_into(&folders).await.unwrap_err();
        assert!(error.contains("could not be put back"), "{error}");
        assert!(folders.rollback.join(RECORD_FILE).is_file());
    }

    #[test]
    fn s13_41_progress_texts_and_numbers() {
        assert_eq!(
            downloading_text("b12503", "vulkan", 42),
            "Installing llama.cpp b12503 (vulkan build): 42%"
        );
        assert_eq!(
            phase_text("b12503", "unpacking"),
            "Installing llama.cpp b12503: unpacking"
        );
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(1, 3), 33);
        assert_eq!(percent(5, 3), 100);
        assert_eq!(percent(u64::MAX, u64::MAX), 100);
        assert_eq!(megabytes(38_603_975), "38.6");
        assert_eq!(megabytes(0), "0.0");
        assert_eq!(megabytes(999_999), "1.0");
    }
}
