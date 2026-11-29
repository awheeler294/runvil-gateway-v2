//! Which build of the speech runtime this computer gets (S-23.4; the
//! owner's decision, DECISIONS.md D-121).
//!
//! On Windows x86-64 and Linux x86-64, `[stt] whisper_backend` `cpu` and
//! `cuda` take that build without checking anything. `auto` takes the CUDA
//! build only when `nvidia-smi` lists a card that `CUDA_VISIBLE_DEVICES`
//! leaves visible and every visible card suits it: a driver of 580 or newer
//! on Windows, 570 or newer on Linux; on Windows a card of compute
//! capability 8.6, 8.9, 12.0 or 12.1; on Linux a C++ runtime from GCC 12 or
//! newer. Otherwise it takes the CPU build. Every other 64-bit system has
//! one build and ignores the setting. Every x86-64 build needs six
//! processor features; a processor without one gets a refusal naming the
//! build and what is missing.

use super::builds::{
    Build, LINUX, LINUX_ARM, LINUX_CUDA, MACOS_ARM, MACOS_X86, WINDOWS, WINDOWS_CUDA,
};
use crate::settings::speech::Backend;
use crate::system::hardware::LIMITS;
use crate::system::nvidia::{self, Card};

/// The processor features every x86-64 build needs (S-23.4).
const FEATURES: [&str; 6] = ["SSE4.2", "AVX", "AVX2", "BMI2", "FMA", "F16C"];

/// The card kinds (compute capabilities) the Windows CUDA build runs on.
const WINDOWS_KINDS: [&str; 4] = ["8.6", "8.9", "12.0", "12.1"];

/// Where Linux's C++ runtime library usually is; the first one found
/// counts.
const CXX_RUNTIMES: [&str; 4] = [
    "/usr/lib/x86_64-linux-gnu/libstdc++.so.6",
    "/lib/x86_64-linux-gnu/libstdc++.so.6",
    "/usr/lib64/libstdc++.so.6",
    "/usr/lib/libstdc++.so.6",
];

/// The symbol version GCC 12's C++ runtime brought, which every newer one
/// keeps.
const GCC12_MARK: &[u8] = b"GLIBCXX_3.4.30";

/// What `auto` looks at on Windows x86-64 and Linux x86-64.
#[derive(Debug, Default)]
pub(crate) struct Look {
    /// The cards `nvidia-smi` lists, in its order.
    pub(crate) cards: Vec<Card>,
    /// Each MIG slice's `MIG-` identifier with its card's `GPU-` identifier.
    pub(crate) slices: Vec<(String, String)>,
    /// `CUDA_VISIBLE_DEVICES`, when set.
    pub(crate) visible: Option<String>,
    /// Linux: whether the system's C++ runtime comes from GCC 12 or newer.
    pub(crate) gcc12: bool,
}

/// The build this computer gets for `backend`, or why there is none it
/// can run. `nvidia-smi` is found through `places` (S-12.3).
pub(crate) fn chosen(backend: Backend, places: &nvidia::Places) -> Result<&'static Build, String> {
    choose(
        std::env::consts::OS,
        std::env::consts::ARCH,
        backend,
        || look(places),
        has_feature,
    )
}

/// The build for system `os` and processor `arch` (as Rust names them) and
/// `backend`; `look` is asked only for `auto` on Windows or Linux x86-64,
/// and `has` says whether the processor has a feature of [`FEATURES`].
pub(crate) fn choose(
    os: &str,
    arch: &str,
    backend: Backend,
    look: impl FnOnce() -> Look,
    has: impl Fn(&str) -> bool,
) -> Result<&'static Build, String> {
    let build = match (os, arch) {
        ("windows", "x86_64") => pick(true, backend, look),
        ("linux", "x86_64") => pick(false, backend, look),
        ("macos", "aarch64") => &MACOS_ARM,
        ("macos", "x86_64") => &MACOS_X86,
        ("linux", "aarch64") => &LINUX_ARM,
        _ => {
            return Err(format!(
                "There is no build of the speech runtime for this system ({os} {arch})."
            ));
        }
    };
    if arch == "x86_64" {
        let missing: Vec<&str> = FEATURES
            .into_iter()
            .filter(|feature| !has(feature))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "The speech runtime build {} needs processor features this computer does not have: {}.",
                build.name,
                missing.join(", ")
            ));
        }
    }
    Ok(build)
}

/// Windows's (`windows`) or Linux's x86-64 build for `backend`.
fn pick(windows: bool, backend: Backend, look: impl FnOnce() -> Look) -> &'static Build {
    let (cpu, cuda) = if windows {
        (&WINDOWS, &WINDOWS_CUDA)
    } else {
        (&LINUX, &LINUX_CUDA)
    };
    match backend {
        Backend::Cuda => cuda,
        Backend::Auto if cuda_suits(windows, &look()) => cuda,
        Backend::Cpu | Backend::Auto => cpu,
    }
}

/// Whether `auto` takes the CUDA build: a card is visible and every
/// visible card suits it (PLAN-32.md, D9).
fn cuda_suits(windows: bool, look: &Look) -> bool {
    let driver = if windows { 580 } else { 570 };
    let cards = visible(look);
    !cards.is_empty()
        && (windows || look.gcc12)
        && cards.iter().all(|card| {
            card.driver.is_some_and(|major| major >= driver)
                && (!windows || WINDOWS_KINDS.contains(&card.kind.as_str()))
        })
}

/// The cards `CUDA_VISIBLE_DEVICES` leaves visible: all when it is not
/// set; else each card an entry names by number, by its `GPU-` identifier
/// or a start of it that only that card has, or by one of its `MIG-`
/// slices. As CUDA itself reads the list, the first entry that names no
/// card ends it, so an empty value, `-1` or a value naming no listed card
/// hides every card.
fn visible(look: &Look) -> Vec<&Card> {
    let Some(value) = &look.visible else {
        return look.cards.iter().collect();
    };
    value
        .split(',')
        .map_while(|entry| {
            if !entry.is_empty() && entry.bytes().all(|b| b.is_ascii_digit()) {
                entry
                    .parse()
                    .ok()
                    .and_then(|number: usize| look.cards.get(number))
            } else if entry.starts_with("GPU-") {
                let mut named = look
                    .cards
                    .iter()
                    .filter(|card| card.uuid.starts_with(entry));
                named.next().filter(|_| named.next().is_none())
            } else if entry.starts_with("MIG-") {
                let (_, uuid) = look.slices.iter().find(|(slice, _)| slice == entry)?;
                look.cards.iter().find(|card| card.uuid == *uuid)
            } else {
                None
            }
        })
        .collect()
}

/// This computer's cards, `CUDA_VISIBLE_DEVICES` and C++ runtime. Each
/// question to `nvidia-smi` is allowed S-12.2's 10 seconds; the MIG slices
/// are asked for only when `CUDA_VISIBLE_DEVICES` names one.
fn look(places: &nvidia::Places) -> Look {
    let visible =
        std::env::var_os("CUDA_VISIBLE_DEVICES").map(|value| value.to_string_lossy().into_owned());
    let program = nvidia::program(places);
    let ask = |args: &[&str]| {
        program
            .as_deref()
            .and_then(|program| nvidia::ask(program, args, LIMITS.nvidia))
            .unwrap_or_default()
    };
    let cards = nvidia::cards(&ask(&nvidia::CARDS));
    let slices = if visible
        .as_deref()
        .is_some_and(|value| value.contains("MIG-"))
    {
        nvidia::slices(&ask(&nvidia::SLICES))
    } else {
        Vec::new()
    };
    let gcc12 = cfg!(target_os = "linux")
        && CXX_RUNTIMES
            .iter()
            .find_map(|path| std::fs::read(path).ok())
            .is_some_and(|bytes| gcc12_runtime(&bytes));
    Look {
        cards,
        slices,
        visible,
        gcc12,
    }
}

/// Whether a C++ runtime library's `bytes` come from GCC 12 or newer.
fn gcc12_runtime(bytes: &[u8]) -> bool {
    bytes
        .windows(GCC12_MARK.len())
        .any(|part| part == GCC12_MARK)
}

/// Whether this processor has `feature`, one of [`FEATURES`].
fn has_feature(feature: &str) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        match feature {
            "SSE4.2" => std::arch::is_x86_feature_detected!("sse4.2"),
            "AVX" => std::arch::is_x86_feature_detected!("avx"),
            "AVX2" => std::arch::is_x86_feature_detected!("avx2"),
            "BMI2" => std::arch::is_x86_feature_detected!("bmi2"),
            "FMA" => std::arch::is_x86_feature_detected!("fma"),
            "F16C" => std::arch::is_x86_feature_detected!("f16c"),
            _ => false,
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = feature;
        false
    }
}

#[cfg(test)]
#[path = "choice-tests.rs"]
mod tests;
