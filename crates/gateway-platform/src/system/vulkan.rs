//! Llama.cpp's Vulkan reading (S-12.5): runs the probe as a separate
//! process, reads one line per device from its text output, and keeps the
//! outcome for the processor fallback (S-13.36).

mod probe;

use super::cards;
use crate::error::PlatformError;
use crate::process::run_with_limit;
use std::path::Path;
use std::process::{Command, ExitCode, ExitStatus};
use std::time::Duration;

/// How long the Vulkan reading may take (S-12.2).
pub(crate) const PROBE_LIMIT: Duration = Duration::from_secs(15);

/// The start of each device line the probe prints.
pub(crate) const DEVICE_PREFIX: &str = "runvil-vulkan-device\t";

/// The hidden command-line switch the probe program is run with.
const PROBE_ARG: &str = "--vulkan-probe";

/// The outcome of one Vulkan reading, kept for the processor fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VulkanReading {
    /// At least one Vulkan device was found.
    Devices,
    /// The probe ran and found no device.
    NoDevice,
    /// The probe did not answer within 15 seconds.
    Timeout,
    /// The probe died of a fault.
    Crashed,
    /// Any other failure.
    Error,
}

/// One device the probe found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    /// Its Vulkan device number.
    pub index: u32,
    /// Integrated GPU, discrete GPU, or not known.
    pub integrated: Option<bool>,
    /// Free memory in bytes.
    pub free: u64,
    /// Total memory in bytes.
    pub total: u64,
    /// Its description (else name).
    pub name: String,
}

/// A probe outcome with its devices read from the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Read {
    pub reading: VulkanReading,
    pub devices: Vec<Device>,
    pub note: Option<String>,
}

/// Runs the probe program in `folder` and reads its output (S-12.5).
pub(crate) fn read(program: &Path, folder: &Path) -> Read {
    let mut command = Command::new(program);
    command.arg(PROBE_ARG).arg(folder);
    interpret(run_with_limit(command, PROBE_LIMIT, Duration::from_secs(2)))
}

/// The reading of a probe that did not run, such as when the Gateway's own
/// program cannot be found.
pub(crate) fn not_run(why: &str) -> Read {
    Read {
        reading: VulkanReading::Error,
        devices: Vec::new(),
        note: Some(cards::probe_failed(why, "")),
    }
}

/// Turns the probe process's result into the reading and its cards.
fn interpret(result: Result<(ExitStatus, String), PlatformError>) -> Read {
    match result {
        Ok((status, output)) => {
            let devices = parse(&output);
            if status.success() {
                Read {
                    reading: if devices.is_empty() {
                        VulkanReading::NoDevice
                    } else {
                        VulkanReading::Devices
                    },
                    devices,
                    note: None,
                }
            } else {
                let how = match status.code() {
                    Some(code) => format!("exit code {code}"),
                    None => status.to_string(),
                };
                Read {
                    reading: reading_of(status),
                    devices: Vec::new(),
                    note: Some(cards::probe_failed(&how, &output)),
                }
            }
        }
        Err(error) => {
            let reading = match error {
                PlatformError::ProcessTimedOut { .. } => VulkanReading::Timeout,
                _ => VulkanReading::Error,
            };
            let note = cards::probe_failed(&error.to_string(), error.process_output());
            Read {
                reading,
                devices: Vec::new(),
                note: Some(note),
            }
        }
    }
}

/// The reading of a probe that ended with `status`: a fault is `crashed`,
/// any other failure `error` (S-13.36).
fn reading_of(status: ExitStatus) -> VulkanReading {
    if is_crash(status) {
        VulkanReading::Crashed
    } else {
        VulkanReading::Error
    }
}

/// Whether `status` is a crash for the Vulkan reading: on Windows an exit
/// code of `0xC0000000` or above, elsewhere a signal (S-13.36). This is
/// broader than S-13.37's hard-crash rule for a model server.
pub(crate) fn is_crash(status: ExitStatus) -> bool {
    if let Some(code) = status.code() {
        if cfg!(windows) {
            let code = u32::from_ne_bytes(code.to_ne_bytes());
            return code >= 0xC000_0000;
        }
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        status.signal().is_some()
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// Reads the device lines in `text`, ignoring any other text.
pub(crate) fn parse(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix(DEVICE_PREFIX)?;
            device(rest)
        })
        .collect()
}

/// Reads one device line after its prefix.
fn device(line: &str) -> Option<Device> {
    let mut parts = line.splitn(5, '\t');
    let index = parts.next()?.parse().ok()?;
    let integrated = match parts.next()? {
        "1" => Some(true),
        "0" => Some(false),
        "-" => None,
        _ => return None,
    };
    let free: u64 = parts.next()?.parse().ok()?;
    let total: u64 = parts.next()?.parse().ok()?;
    let name = flat(parts.next()?);
    if name.is_empty() {
        return None;
    }
    Some(Device {
        index,
        integrated,
        free: free.min(total),
        total,
        name,
    })
}

/// Turns the devices into cards, with the vendor read from the name (S-12.8).
pub(crate) fn to_cards(devices: &[Device]) -> Vec<cards::Card> {
    devices
        .iter()
        .map(|device| cards::Card {
            index: device.index,
            device: format!("Vulkan{}", device.index),
            vendor: cards::vendor(&device.name),
            backend: "vulkan",
            name: device.name.clone(),
            total_bytes: device.total,
            free_bytes: device.free,
            integrated: device.integrated,
        })
        .collect()
}

/// Runs the hidden probe for `folder`, printing one line per device.
pub fn probe_main(folder: &Path) -> ExitCode {
    probe::run(folder)
}

/// The probe program: the Gateway's own executable, never a bare name that
/// PATH could resolve.
pub(crate) fn probe_program() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("cannot find the Gateway's program: {error}"))
}

/// The probe's device line for `device`.
pub(crate) fn device_line(device: &Device) -> String {
    let integrated = match device.integrated {
        Some(true) => "1",
        Some(false) => "0",
        None => "-",
    };
    format!(
        "{DEVICE_PREFIX}{}\t{integrated}\t{}\t{}\t{}",
        device.index,
        device.free,
        device.total,
        flat(&device.name)
    )
}

/// `text` with any run of whitespace, including tabs and line breaks, made
/// one space, so a device stays on one line.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
#[path = "vulkan-tests.rs"]
mod tests;
