//! Picking the build file from a release (S-13.7) and, for a CUDA build,
//! NVIDIA's libraries file (S-13.17).
//!
//! Build files are named `llama-<tag>-bin-<system>.zip` or `.tar.gz`, the
//! `<system>` part coming from [`system_part`]'s table. Among CUDA builds
//! the highest CUDA version whose major number is at most the driver's,
//! and that has its libraries file, is picked; among ROCm builds the
//! highest version. An automatic choice steps down to `vulkan`, then
//! `cpu`, when the release has no build for it, and never up: a `cpu`
//! choice stays `cpu` (OVERNIGHT-DECISIONS.md 179). A step down says why.

use super::choose::{Choice, Platform};
use super::github::{Asset, Release};
use crate::system::hardware::Hardware;

/// Where a version goes in a `<system>` part.
const VERSION: &str = "{v}";

/// The steps an automatic choice goes down, in order (S-13.7).
const STEPS_DOWN: [&str; 2] = ["vulkan", "cpu"];

/// The build file picked, and NVIDIA's libraries file with a CUDA build.
#[derive(Debug, Clone)]
pub(crate) struct Picked<'a> {
    /// The backend of the build picked (after any step down).
    pub(crate) backend: &'static str,
    /// The build file.
    pub(crate) build: &'a Asset,
    /// NVIDIA's libraries file, for a CUDA build (S-13.17).
    pub(crate) runtime: Option<&'a Asset>,
    /// Why an automatic choice stepped down, for the log; `None` when it
    /// did not.
    pub(crate) step_down: Option<String>,
}

/// The `<system>` part of a build file's name for `backend` on `platform`
/// (S-13.7's table), with `{v}` where the CUDA or ROCm version goes; `None`
/// when llama.cpp publishes no such build.
pub(crate) fn system_part(platform: Platform, backend: &str) -> Option<&'static str> {
    Some(match (platform.os, platform.arch, backend) {
        ("windows", "x86_64", "cpu") => "win-cpu-x64",
        ("windows", "x86_64", "vulkan") => "win-vulkan-x64",
        ("windows", "x86_64", "cuda") => "win-cuda-{v}-x64",
        ("windows", "x86_64", "rocm") => "win-rocm-{v}-x64",
        ("windows", "aarch64", "cpu") => "win-cpu-arm64",
        ("windows", "aarch64", "vulkan") => "win-vulkan-arm64",
        ("windows", "aarch64", "cuda") => "win-cuda-{v}-arm64",
        ("linux", "x86_64", "cpu") => "ubuntu-x64",
        ("linux", "x86_64", "vulkan") => "ubuntu-vulkan-x64",
        ("linux", "x86_64", "cuda") => "ubuntu-cuda-{v}-x64",
        ("linux", "x86_64", "rocm") => "ubuntu-rocm-{v}-x64",
        ("linux", "aarch64", "cpu") => "ubuntu-arm64",
        ("linux", "aarch64", "vulkan") => "ubuntu-vulkan-arm64",
        ("linux", "aarch64", "cuda") => "ubuntu-cuda-{v}-arm64",
        ("macos", "aarch64", "cpu" | "metal") => "macos-arm64",
        ("macos", "x86_64", "cpu" | "metal") => "macos-x64",
        _ => return None,
    })
}

/// The build of `release` for `choice` (S-13.7): the backend's own, else,
/// for an automatic choice, the steps below it: `vulkan`, then `cpu`.
pub(crate) fn pick<'a>(
    release: &'a Release,
    choice: Choice,
    hardware: &Hardware,
    platform: Platform,
) -> Result<Picked<'a>, String> {
    // An automatic choice only ever steps down (OVERNIGHT-DECISIONS.md
    // 179): only the steps below the backend chosen are tried.
    let mut order = vec![choice.backend];
    if choice.automatic {
        let below = STEPS_DOWN
            .iter()
            .position(|step| *step == choice.backend)
            .map_or(0, |at| at + 1);
        order.extend(STEPS_DOWN.iter().skip(below));
    }
    for (index, backend) in order.iter().enumerate() {
        if let Some(mut picked) = pick_backend(release, backend, hardware, platform) {
            if let Some(missing) = order.get(..index).filter(|missing| !missing.is_empty()) {
                picked.step_down = Some(step_down_text(
                    missing,
                    backend,
                    platform,
                    &release.tag_name,
                ));
            }
            return Ok(picked);
        }
    }
    Err(no_build(choice.backend, platform, &release.tag_name))
}

/// Why an automatic choice stepped down to `backend`: the `missing` builds
/// (OVERNIGHT-DECISIONS.md 179).
fn step_down_text(missing: &[&str], backend: &str, platform: Platform, tag: &str) -> String {
    format!(
        "{}; using the {backend} build instead",
        no_build(&missing.join(" or "), platform, tag)
    )
}

/// S-13.7's error for a backend with no build.
pub(crate) fn no_build(backend: &str, platform: Platform, tag: &str) -> String {
    format!(
        "no {backend} build of llama.cpp is published for this computer ({} {}) in release {tag}",
        platform.os, platform.arch
    )
}

/// The build of `release` for exactly `backend`, if it has one.
fn pick_backend<'a>(
    release: &'a Release,
    backend: &'static str,
    hardware: &Hardware,
    platform: Platform,
) -> Option<Picked<'a>> {
    let part = system_part(platform, backend)?;
    let tag = &release.tag_name;
    let Some((before, after)) = part.split_once(VERSION) else {
        let build = build_file(release, part)?;
        return Some(Picked {
            backend,
            build,
            runtime: None,
            step_down: None,
        });
    };
    let start = format!("llama-{tag}-bin-{before}");
    let driver_major = hardware.cuda_version.map(|(major, _)| major);
    let mut best: Option<(Vec<u32>, Picked<'a>)> = None;
    for asset in &release.assets {
        let Some(version) = archive_stem(&asset.name)
            .and_then(|stem| stem.strip_prefix(&start))
            .and_then(|rest| rest.strip_suffix(after))
        else {
            continue;
        };
        let Some(numbers) = version_numbers(version) else {
            continue;
        };
        let runtime = if backend == "cuda" {
            // The driver's major number caps the version (S-13.7), and a
            // build without its libraries counts as not published
            // (S-13.17).
            if driver_major.is_none_or(|major| numbers.first().is_none_or(|first| *first > major)) {
                continue;
            }
            let system = format!("{before}{version}{after}");
            let Some(runtime) = runtime_file(release, &system, platform) else {
                continue;
            };
            Some(runtime)
        } else {
            None
        };
        if best.as_ref().is_none_or(|(highest, _)| numbers > *highest) {
            let picked = Picked {
                backend,
                build: asset,
                runtime,
                step_down: None,
            };
            best = Some((numbers, picked));
        }
    }
    best.map(|(_, picked)| picked)
}

/// `name` without its `.zip` or `.tar.gz`, if it has one.
fn archive_stem(name: &str) -> Option<&str> {
    name.strip_suffix(".zip")
        .or_else(|| name.strip_suffix(".tar.gz"))
}

/// The numbers of a version such as `12.4`; `None` when it is not one.
fn version_numbers(version: &str) -> Option<Vec<u32>> {
    version
        .split('.')
        .map(|part| {
            (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
                .then(|| part.parse().ok())
                .flatten()
        })
        .collect()
}

/// The build file `llama-<tag>-bin-<system>.zip` (or `.tar.gz`).
fn build_file<'a>(release: &'a Release, system: &str) -> Option<&'a Asset> {
    let stem = format!("llama-{}-bin-{system}", release.tag_name);
    release
        .assets
        .iter()
        .find(|asset| archive_stem(&asset.name) == Some(stem.as_str()))
}

/// NVIDIA's libraries file for the CUDA build `system` (S-13.17):
/// `cudart-llama-bin-<system>.zip` on Windows,
/// `cudart-llama-<tag>-bin-<system>.tar.gz` elsewhere.
fn runtime_file<'a>(release: &'a Release, system: &str, platform: Platform) -> Option<&'a Asset> {
    let name = if platform.os == "windows" {
        format!("cudart-llama-bin-{system}.zip")
    } else {
        format!("cudart-llama-{}-bin-{system}.tar.gz", release.tag_name)
    };
    release.assets.iter().find(|asset| asset.name == name)
}

#[cfg(test)]
#[path = "pick-tests.rs"]
mod tests;
