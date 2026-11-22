//! How the file manager is opened (S-19.32): started and not waited for.
//! Windows: a file with `explorer /select,"<file>"`, or the folder above
//! when the path holds `"`; a folder with `explorer "<folder>"`, always
//! quoted so a comma in its name cannot split it. The argument is written
//! on the command line as it is, so the quotes reach Explorer unchanged.
//! Explorer is started by its full path in the Windows folder Windows
//! names, never looked for, and outside the Gateway's job, as the browser
//! is ([`crate::startup::detached`]), so its window stays open whatever
//! happens to the Gateway. macOS: `open -R <file>`, `open <folder>`.
//! Elsewhere: `xdg-open` on the file's folder, or on the folder.
//!
//! Test builds (the test safeguard's, R-41, R-49) never start it: they add
//! the command line, its parts separated by tabs, as a line to
//! `test-revealed.txt` in the state folder, which the safeguard has checked
//! is inside the test's temporary folder; the tests read it there.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The system a command is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum System {
    /// Windows: Explorer.
    Windows,
    /// macOS: `open`.
    MacOs,
    /// Elsewhere: `xdg-open`.
    Other,
}

impl System {
    /// The system the Gateway runs on.
    pub(crate) const fn this() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// One part of a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    /// An argument, quoted by the system as needed.
    Plain(OsString),
    /// An argument written on Windows' command line exactly as it is.
    Raw(String),
}

/// A program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    /// The program.
    pub(crate) program: PathBuf,
    /// Its arguments.
    pub(crate) parts: Vec<Part>,
}

impl Command {
    /// The command line, its parts separated by tabs (as the test record
    /// keeps it).
    #[cfg(debug_assertions)]
    pub(crate) fn line(&self) -> String {
        std::iter::once(self.program.to_string_lossy().into_owned())
            .chain(self.parts.iter().map(|part| match part {
                Part::Plain(text) => text.to_string_lossy().into_owned(),
                Part::Raw(text) => text.clone(),
            }))
            .collect::<Vec<_>>()
            .join("\t")
    }
}

/// The folder above `place`, or `place` when it has none.
fn above(place: &Path) -> PathBuf {
    place
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(place)
        .to_path_buf()
}

/// The command that opens the file manager on `system` at `place`, a
/// folder when `folder` is true, else a file shown selected (S-19.32); or
/// why Explorer cannot be found.
pub(crate) fn command(system: System, place: &Path, folder: bool) -> Result<Command, String> {
    let plain = |path: &Path| Part::Plain(path.as_os_str().to_owned());
    let quoted = |path: &Path| Part::Raw(format!("\"{}\"", path.to_string_lossy()));
    Ok(match (system, folder) {
        (System::Windows, true) => Command {
            program: explorer()?,
            parts: vec![quoted(place)],
        },
        (System::Windows, false) => {
            let text = place.to_string_lossy();
            let parts = if text.contains('"') {
                vec![quoted(&above(place))]
            } else {
                vec![Part::Raw(format!("/select,\"{text}\""))]
            };
            Command {
                program: explorer()?,
                parts,
            }
        }
        (System::MacOs, true) => Command {
            program: "open".into(),
            parts: vec![plain(place)],
        },
        (System::MacOs, false) => Command {
            program: "open".into(),
            parts: vec![Part::Plain("-R".into()), plain(place)],
        },
        (System::Other, true) => Command {
            program: "xdg-open".into(),
            parts: vec![plain(place)],
        },
        (System::Other, false) => Command {
            program: "xdg-open".into(),
            parts: vec![plain(&above(place))],
        },
    })
}

/// `explorer.exe` in the Windows folder, as Windows itself names it, not
/// as an environment variable says; when Windows cannot say, nothing is
/// started.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "the Windows folder is read only through the Windows API (windows-sys)"
)]
fn explorer() -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStringExt as _;
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut buffer = vec![0_u16; 260];
    // A second try is for a folder longer than the first buffer.
    for _ in 0..2 {
        let size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        // SAFETY: the buffer holds `size` UTF-16 units, all the call may
        // write.
        let written = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), size) };
        let written = usize::try_from(written).unwrap_or(0);
        if written == 0 {
            return Err(format!(
                "cannot find the Windows folder: {}",
                std::io::Error::last_os_error()
            ));
        }
        if written < buffer.len() {
            // It fitted: `written` units, without the ending null.
            buffer.truncate(written);
            return Ok(PathBuf::from(OsString::from_wide(&buffer)).join("explorer.exe"));
        }
        // Too small: `written` is the size needed, the ending null included.
        buffer.resize(written, 0);
    }
    Err("cannot find the Windows folder: its name keeps growing".to_owned())
}

/// Explorer exists only on Windows.
#[cfg(not(windows))]
fn explorer() -> Result<PathBuf, String> {
    Err("Explorer is only on Windows".to_owned())
}

/// What opens the file manager.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Opener {
    /// Starts the file manager (release builds).
    #[cfg(not(debug_assertions))]
    #[default]
    System,
    /// Test builds: adds the command line to the record at this path.
    #[cfg(debug_assertions)]
    Record(PathBuf),
    /// Test builds, until a record is set: cannot start it.
    #[cfg_attr(debug_assertions, default)]
    #[cfg(debug_assertions)]
    Fails,
}

impl Opener {
    /// Opens the file manager at `place` (a folder when `folder`), not
    /// waiting for it; or why it cannot be started.
    pub(crate) fn open(&self, place: &Path, folder: bool) -> Result<(), String> {
        let command = command(System::this(), place, folder)?;
        match self {
            #[cfg(not(debug_assertions))]
            Self::System => start(&command),
            #[cfg(debug_assertions)]
            Self::Record(path) => record(path, &command.line()),
            #[cfg(debug_assertions)]
            Self::Fails => Err(format!("{} was not started", command.program.display())),
        }
    }
}

/// Test builds: adds `line` to the record at `path`.
#[cfg(debug_assertions)]
fn record(path: &Path, line: &str) -> Result<(), String> {
    use std::io::Write as _;
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?;
            file.write_all(format!("{line}\n").as_bytes())
        });
    written.map_err(|error| format!("cannot record it in {}: {error}", path.display()))
}

/// Starts `command` detached from the Gateway and outside its job, and
/// does not wait for it.
#[cfg(not(debug_assertions))]
fn start(command: &Command) -> Result<(), String> {
    let mut plain = Vec::new();
    let mut raw = None;
    for part in &command.parts {
        match part {
            Part::Plain(text) => plain.push(text.as_os_str()),
            Part::Raw(text) => raw = Some(text.as_str()),
        }
    }
    crate::startup::detached::start_with(&command.program, &plain, raw)
        .map_err(|error| format!("cannot start {}: {error}", command.program.display()))
}
