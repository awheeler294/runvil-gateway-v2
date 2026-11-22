//! Choosing the llama.cpp backend (S-13.6): the one asked for, else the
//! remembered choice, else the automatic choice for this computer's
//! hardware (S-13.5).

use super::record::BACKENDS;
use crate::system::hardware::Hardware;

/// The value that asks for the automatic choice.
pub(crate) const AUTO: &str = "auto";

/// The operating system and processor, as Rust names them
/// (`std::env::consts::OS` and `ARCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Platform {
    /// `windows`, `linux`, `macos`, ...
    pub(crate) os: &'static str,
    /// `x86_64`, `aarch64`, ...
    pub(crate) arch: &'static str,
}

impl Platform {
    /// This computer.
    pub(crate) const fn this() -> Self {
        Self {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
        }
    }

    /// Whether this is a Mac.
    fn macos(self) -> bool {
        self.os == "macos"
    }

    /// Whether this is a Mac with Apple Silicon.
    fn apple_silicon(self) -> bool {
        self.macos() && self.arch == "aarch64"
    }
}

/// A backend, and whether it was chosen automatically (which lets the
/// build pick step down, S-13.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Choice {
    /// `cpu`, `cuda`, `rocm`, `vulkan` or `metal`.
    pub(crate) backend: &'static str,
    /// Whether it is the automatic choice.
    pub(crate) automatic: bool,
}

/// The backend (S-13.6): `asked` (`--backend`, the routes' `backend`),
/// else `remembered` (the record's `backend_choice`, S-13.19), else
/// automatic; `auto` asks for the automatic choice.
pub(crate) fn choose(
    asked: Option<&str>,
    remembered: Option<&str>,
    hardware: &Hardware,
    platform: Platform,
) -> Result<Choice, String> {
    if let Some(asked) = asked {
        if asked == AUTO {
            return Ok(automatic(hardware, platform));
        }
        let backend = known(asked).ok_or_else(|| {
            format!(
                "unknown llama.cpp backend \"{asked}\"; choose one of auto, cpu, cuda, rocm, vulkan, metal"
            )
        })?;
        return named(backend, hardware, platform);
    }
    match remembered {
        None | Some(AUTO) => Ok(automatic(hardware, platform)),
        Some(remembered) => {
            let backend = known(remembered).ok_or_else(|| {
                format!(
                    "this install records an unsupported llama.cpp backend choice (\"{remembered}\"); install with --backend to replace it"
                )
            })?;
            named(backend, hardware, platform)
        }
    }
}

/// `value` as one of the five backends, if it is one.
fn known(value: &str) -> Option<&'static str> {
    BACKENDS.into_iter().find(|backend| *backend == value)
}

/// A backend named by someone: checked against the hardware; on Apple
/// Silicon `cpu` means `metal`.
fn named(backend: &'static str, hardware: &Hardware, platform: Platform) -> Result<Choice, String> {
    match backend {
        "cuda" if hardware.nvidia_generations.is_empty() => {
            Err("a CUDA build needs an NVIDIA card that nvidia-smi can see".to_owned())
        }
        "rocm" if hardware.amd_targets.is_empty() => Err(
            "a ROCm build needs an AMD card that ROCm's tools (rocminfo or hipinfo) can see"
                .to_owned(),
        ),
        "cpu" if platform.apple_silicon() => Ok(Choice {
            backend: "metal",
            automatic: false,
        }),
        _ => Ok(Choice {
            backend,
            automatic: false,
        }),
    }
}

/// The automatic choice: macOS `metal`; any NVIDIA card `cuda`; AMD with a
/// target ROCm's tools see `rocm`; Intel or AMD `vulkan`; otherwise `cpu`.
pub(crate) fn automatic(hardware: &Hardware, platform: Platform) -> Choice {
    let backend = if platform.macos() {
        "metal"
    } else if !hardware.nvidia_generations.is_empty() {
        "cuda"
    } else if hardware.amd && !hardware.amd_targets.is_empty() {
        "rocm"
    } else if hardware.intel || hardware.amd {
        "vulkan"
    } else {
        "cpu"
    };
    Choice {
        backend,
        automatic: true,
    }
}

#[cfg(test)]
#[path = "choose-tests.rs"]
mod tests;
