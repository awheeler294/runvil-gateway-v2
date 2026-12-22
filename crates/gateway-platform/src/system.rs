//! The computer and its cards: `GET /admin/system`, for the
//! page's title bar.
//!
//! The processor, memory and drives are read through `windows-sys` on
//! Windows and `/proc`, `/sys` and `statvfs` on Linux (`machine`); the free
//! disk space is the drive with the least of it among the program's own
//! folders (`Disk`); `/admin/system` detects the cards from llama.cpp's
//! Vulkan libraries for a Vulkan build, else the model server program's
//! device list (`cards`), reusing the last detection for 5 seconds or until
//! the program changes. A load that may fall back to the processor asks the
//! Vulkan probe afresh (S-12.9); a load that may not fall back, such as a
//! CPU build or by-hand placement, asks neither the probe nor the device
//! list.
//!
//! A detection runs by itself, apart from the requests: every request
//! while it runs shares it, a request that is dropped leaves it running,
//! and a request waits for it at most `WAIT`, so a hung graphics driver
//! never keeps an answer past Workshop's 30-second limit.

pub(crate) mod cards;
pub(crate) mod hardware;
mod machine;
pub(crate) mod nvidia;
pub(crate) mod vulkan;

use self::cards::Listed;
pub use self::cards::{Card, backend as ggml_backend};
pub use self::hardware::{Hardware, HardwareTools};
use self::machine::{Cpu, Disk, Ram, SystemDrives};
#[cfg(not(windows))]
pub(crate) use self::machine::{external_mount_roots, is_remote_mount};
pub use self::nvidia::{NvidiaCard, NvidiaMigSlice};
pub use self::vulkan::{VulkanReading, probe_main};
use schemars::JsonSchema;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// How old a card detection may be and still be used.
pub(crate) const FRESH: Duration = Duration::from_secs(5);

/// How long a request waits for a detection under way before it answers
/// without the cards.
pub(crate) const WAIT: Duration = Duration::from_secs(6);

/// `gpu_note` while a detection is still under way after [`WAIT`].
pub(crate) const STILL_RUNNING: &str = "the graphics card detection has not answered yet";

/// The download source in effect: the MVP downloads only from
/// Hugging Face.
const HUB: &str = "huggingface";

/// The cards found, and how (S-12.10's `gpu_*` fields).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    /// The model server's build.
    backend: &'static str,
    /// The tool that gave the list: `vulkan-probe`, `list-devices` or `none`.
    source: &'static str,
    /// Why the tool did not answer, if it did not.
    note: Option<String>,
    /// The cards.
    cards: Vec<Card>,
    /// The Vulkan reading's outcome, for the processor fallback (S-13.36).
    reading: VulkanReading,
}

/// One finished detection: what it was of, when it ended, what it found.
#[derive(Debug)]
struct Detection {
    program: PathBuf,
    ended: Instant,
    found: Found,
}

/// The last finished detection and the one under way, if any.
#[derive(Debug, Default)]
struct Detections {
    last: Option<Detection>,
    running: Option<(PathBuf, watch::Receiver<Option<Found>>)>,
}

/// `GET /admin/system`'s body.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[schemars(rename = "SystemReport")]
pub struct Report {
    cpu: Cpu,
    ram: Option<Ram>,
    disk: Disk,
    gpu_backend: &'static str,
    gpu_source: &'static str,
    gpu_note: Option<String>,
    gpus: Vec<Card>,
    hub: &'static str,
}

/// The system area's state: the folders it measures, the model server
/// program in use, and the card detections; all fields are private.
#[derive(Debug)]
pub struct System {
    folders: Vec<PathBuf>,
    program: Mutex<Option<PathBuf>>,
    detections: Arc<Mutex<Detections>>,
}

/// The space free to this user, in bytes, on the drive of `folder` at
/// itself or its nearest existing parent, as `GET /admin/system`
/// reads drives; `None` when it cannot be read.
#[must_use]
pub fn free_space(folder: &Path) -> Option<u64> {
    use self::machine::Drives as _;
    let located = self::machine::locate(folder)?;
    let mount = SystemDrives.mount_point(&located)?;
    SystemDrives
        .space(&mount)
        .map(|(total, free)| free.min(total))
}

/// The size of the drive holding the folder `folder` (at itself or its
/// nearest existing parent) and the space free to this user, in bytes, as
/// [`free_space`] reads drives; `None` when they cannot be read.
/// The caller judges the folder before it is touched.
#[must_use]
pub fn drive_space(folder: &Path) -> Option<(u64, u64)> {
    use self::machine::Drives as _;
    let located = self::machine::locate(folder)?;
    let mount = SystemDrives.mount_point(&located)?;
    SystemDrives
        .space(&mount)
        .map(|(total, free)| (total, free.min(total)))
}

/// `mutex`'s value, also after a panic elsewhere.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl System {
    /// The state for `folders`, with no model server program known yet.
    #[must_use]
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            program: Mutex::new(None),
            detections: Arc::new(Mutex::new(Detections::default())),
        }
    }

    /// Records the model server program in use, once start-up has found
    /// it, or that there is none.
    pub fn use_program(&self, program: Option<PathBuf>) {
        *locked(&self.program) = program;
    }

    /// The report; `paths` says whether the caller may see folders (the
    /// sign-in cookie may, the key may not, S-3.9). The computer's own
    /// readings are made while the cards are found.
    pub async fn report(&self, paths: bool) -> Report {
        let folders = self.folders.clone();
        let reading = tokio::task::spawn_blocking(move || {
            (
                self::machine::cpu(),
                self::machine::ram(),
                self::machine::reading(&folders, &SystemDrives),
            )
        });
        let (found, read) = tokio::join!(self.cards(), reading);
        let (cpu, ram, disk) = read.unwrap_or((
            Cpu {
                logical_cores: None,
                physical_cores: None,
            },
            None,
            Disk::UNKNOWN,
        ));
        Report {
            cpu,
            ram,
            disk: if paths { disk } else { disk.without_path() },
            gpu_backend: found.backend,
            gpu_source: found.source,
            gpu_note: found.note,
            gpus: found.cards,
            hub: HUB,
        }
    }

    /// The cards the model server reports, for the embedding
    /// helper's `auto` device.
    pub async fn card_list(&self) -> Vec<Card> {
        self.cards().await.cards
    }

    /// Detects the build and cards of `program` afresh, without using the
    /// 5-second cache (S-12.1, S-12.9, S-12.13). While the model server
    /// program in use is still `program`, the result becomes the last
    /// detection for `/admin/system`; any detection under way is left alone.
    pub async fn cards_afresh(&self, program: &Path) -> (&'static str, Vec<Card>) {
        let path = program.to_path_buf();
        let found = tokio::task::spawn_blocking(move || detect(&path))
            .await
            .unwrap_or_else(|_| Found {
                backend: "unknown",
                source: "none",
                note: Some("the device list could not be read".to_owned()),
                cards: Vec::new(),
                reading: VulkanReading::Error,
            });
        self.remember_detection(program, &found);
        (found.backend, found.cards)
    }

    /// [`Self::cards_afresh`] on the caller's thread, for start-up's
    /// synchronous load steps (S-12.13).
    pub fn cards_afresh_now(&self, program: &Path) -> (&'static str, Vec<Card>) {
        let found = detect(program);
        self.remember_detection(program, &found);
        (found.backend, found.cards)
    }

    /// Keeps `found` as the last detection for `/admin/system` while the
    /// model server program in use is still `program`.
    fn remember_detection(&self, program: &Path, found: &Found) {
        let current = locked(&self.program);
        if current.as_deref() == Some(program) {
            drop(current);
            let mut detections = locked(&self.detections);
            detections.last = Some(Detection {
                program: program.to_path_buf(),
                ended: Instant::now(),
                found: found.clone(),
            });
        }
    }

    /// Reads `program`'s Vulkan probe afresh for a load that may fall back
    /// (S-12.9), without the device-list fallback: `None` when `program`'s
    /// build is not Vulkan. While the model server program in use is still
    /// `program`, a probe that found devices becomes the last detection for
    /// the 5-second cache and any other outcome clears the cache so
    /// `/admin/system` detects afresh; any detection under way is left
    /// alone.
    #[must_use]
    pub fn vulkan_reading(&self, program: &Path) -> Option<VulkanReading> {
        if self::cards::backend(program) != "vulkan" {
            return None;
        }
        let folder = program
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let read = match self::vulkan::probe_program() {
            Ok(probe) => self::vulkan::read(&probe, folder),
            Err(why) => self::vulkan::not_run(&why),
        };
        self.remember_reading(program, &read);
        Some(read.reading)
    }

    /// Keeps `read` as the last detection only while the program in use is
    /// still `program`, leaving any detection under way alone.
    fn remember_reading(&self, program: &Path, read: &self::vulkan::Read) {
        let current = locked(&self.program);
        if current.as_deref() != Some(program) {
            return;
        }
        let mut detections = locked(&self.detections);
        if read.reading == VulkanReading::Devices {
            detections.last = Some(Detection {
                program: program.to_path_buf(),
                ended: Instant::now(),
                found: Found {
                    backend: "vulkan",
                    source: "vulkan-probe",
                    note: None,
                    cards: self::vulkan::to_cards(&read.devices),
                    reading: read.reading,
                },
            });
        } else {
            detections.last = None;
        }
    }

    /// The cards: the last detection when it is of the program in use and
    /// ended at most [`FRESH`] ago; else the detection under way, started
    /// now if there is none, waited for at most [`WAIT`].
    async fn cards(&self) -> Found {
        let Some(program) = locked(&self.program).clone() else {
            return Found {
                backend: self::cards::backend_without_program(),
                source: "none",
                note: None,
                cards: Vec::new(),
                reading: VulkanReading::Error,
            };
        };
        let mut receiver = {
            let mut detections = locked(&self.detections);
            if let Some(last) = &detections.last
                && last.program == program
                && last.ended.elapsed() <= FRESH
            {
                return last.found.clone();
            }
            match &detections.running {
                Some((running, receiver)) if *running == program => receiver.clone(),
                _ => {
                    let receiver = start(Arc::clone(&self.detections), program.clone());
                    detections.running = Some((program.clone(), receiver.clone()));
                    receiver
                }
            }
        };
        let finished = tokio::time::timeout(WAIT, receiver.wait_for(Option::is_some)).await;
        match finished {
            Ok(Ok(found)) => found.clone(),
            _ => None,
        }
        .unwrap_or_else(|| Found {
            backend: self::cards::backend(&program),
            source: "none",
            note: Some(STILL_RUNNING.to_owned()),
            cards: Vec::new(),
            reading: VulkanReading::Error,
        })
    }
}

/// Starts a detection for `program` on its own: when it ends, it is kept
/// as the last one in `detections` and sent to whoever waits for it.
fn start(detections: Arc<Mutex<Detections>>, program: PathBuf) -> watch::Receiver<Option<Found>> {
    let (send, receive) = watch::channel(None);
    tokio::spawn(async move {
        let path = program.clone();
        let found = tokio::task::spawn_blocking(move || detect(&path))
            .await
            .unwrap_or_else(|_| Found {
                backend: "unknown",
                source: "none",
                note: Some("the device list could not be read".to_owned()),
                cards: Vec::new(),
                reading: VulkanReading::Error,
            });
        {
            let mut detections = locked(&detections);
            if detections
                .running
                .as_ref()
                .is_some_and(|(running, _)| *running == program)
            {
                detections.running = None;
            }
            detections.last = Some(Detection {
                program,
                ended: Instant::now(),
                found: found.clone(),
            });
        }
        // Nobody may be waiting any more; the detection is kept anyway.
        let _ = send.send(Some(found));
    });
    receive
}

/// Detects the cards of the model server program at `program`: its
/// build, then llama.cpp's Vulkan reading for a Vulkan build, else its
/// device list.
fn detect(program: &Path) -> Found {
    let backend = self::cards::backend(program);
    if backend == "vulkan" {
        let folder = program
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let read = match self::vulkan::probe_program() {
            Ok(program) => self::vulkan::read(&program, folder),
            Err(why) => self::vulkan::not_run(&why),
        };
        if read.reading == VulkanReading::Devices {
            return Found {
                backend,
                source: "vulkan-probe",
                note: None,
                cards: self::vulkan::to_cards(&read.devices),
                reading: read.reading,
            };
        }
        return match self::cards::list_devices(program) {
            Listed::Cards(cards) => Found {
                backend,
                source: "list-devices",
                note: read.note,
                cards,
                reading: read.reading,
            },
            Listed::Failed(reason) => {
                tracing::debug!("no graphics cards read: {reason}");
                Found {
                    backend,
                    source: "none",
                    note: read.note.or(Some(reason)),
                    cards: Vec::new(),
                    reading: read.reading,
                }
            }
        };
    }
    match self::cards::list_devices(program) {
        Listed::Cards(cards) => Found {
            backend,
            source: "list-devices",
            note: None,
            cards,
            reading: VulkanReading::Error,
        },
        Listed::Failed(reason) => {
            tracing::debug!("no graphics cards read: {reason}");
            Found {
                backend,
                source: "none",
                note: Some(reason),
                cards: Vec::new(),
                reading: VulkanReading::Error,
            }
        }
    }
}

#[cfg(test)]
#[path = "system-tests.rs"]
mod tests;
