//! Which drive letters are this computer's own (S-2.18, S-19.21;
//! PLAN-22.md question 2), worked out without touching any drive, so a
//! mapped network drive is never opened and its computer never contacted
//! (Windows would send the user's sign-in to it).
//!
//! A letter is judged in two steps, each a question Windows answers from
//! its own table of names, never from the drive: first the device the
//! letter names (`QueryDosDeviceW`). Only a device known to be this
//! computer's own counts ([`local_device`]: a disk volume, CD or floppy);
//! anything else (network redirectors, `\Device\Mup`, WebDAV, any device
//! not known) makes it another computer's, and nothing more is asked. Only
//! then its type (`GetDriveTypeW`): fixed, or removable, CD or RAM disk
//! (local), unknown or remote (another computer's), or no such drive. A
//! letter put on a folder (`subst`) is judged by that folder's drive, by
//! the same table. The letters in use come from `GetLogicalDrives`, a bit
//! mask.
//!
//! Every path the Gateway judges by its text before a file call is also
//! judged here ([`on_another_computer`], through
//! [`crate::settings::is_network_path`]): a path on a mapped network drive
//! counts as another computer's. Unit tests never ask Windows: they use a
//! stand-in table (`StandIn`, test builds of unit tests only), or none. The folder browser touches a path
//! only on a local drive ([`place_of`]); the drive roots it lists are the
//! fixed drives only ([`Kind::Fixed`]).

use std::fmt;
use std::path::{Component, Path, PathBuf, Prefix};

/// `GetDriveTypeW`: no drive at that letter.
pub(crate) const NO_ROOT_DIR: u32 = 1;
/// `GetDriveTypeW`: a removable drive.
pub(crate) const REMOVABLE: u32 = 2;
/// `GetDriveTypeW`: a fixed drive.
pub(crate) const FIXED: u32 = 3;
/// `GetDriveTypeW`: another computer's drive (like any other type not
/// named here, it counts as another computer's).
#[cfg(test)]
pub(crate) const REMOTE: u32 = 4;
/// `GetDriveTypeW`: a CD or DVD drive.
pub(crate) const CDROM: u32 = 5;
/// `GetDriveTypeW`: a RAM disk.
pub(crate) const RAMDISK: u32 = 6;

/// What Windows says about the drive letters, from its own tables.
pub(crate) trait Table: fmt::Debug + Send + Sync {
    /// The letters in use, `A` to `Z`.
    fn letters(&self) -> Vec<char>;
    /// The device `<letter>:` names; `None` when there is none.
    fn target(&self, letter: char) -> Option<String>;
    /// The drive type number of `<letter>:\`.
    fn kind(&self, letter: char) -> u32;
    /// The root folder of `letter`.
    fn root(&self, letter: char) -> PathBuf {
        PathBuf::from(format!("{letter}:\\"))
    }
    /// Whether the folder `root` can be listed (a fixed drive only).
    fn answers(&self, root: &Path) -> bool {
        std::fs::read_dir(root).is_ok()
    }
    /// Whether this table puts `path` on another computer's drive whatever
    /// its letter: only a unit test's stand-in does (Windows makes no link
    /// to a drive that is not there); Windows' own table never.
    fn marked_remote(&self, _path: &Path) -> bool {
        false
    }
}

/// What a drive letter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A fixed drive of this computer.
    Fixed,
    /// A removable, CD or RAM drive of this computer.
    OtherLocal,
    /// Another computer's, or not known: never touched.
    Remote,
    /// No drive at that letter.
    Absent,
}

/// Whether the device text `target` is one of this computer's own: a disk
/// volume, CD or floppy device (`\Device\HarddiskVolume<n>`,
/// `\Device\CdRom<n>`, `\Device\Floppy<n>`, letter case ignored). Anything
/// else (network redirectors, `\Device\Mup`, WebDAV, devices not known)
/// counts as another computer's.
pub(crate) fn local_device(target: &str) -> bool {
    let lower = target.to_lowercase();
    [
        r"\device\harddiskvolume",
        r"\device\cdrom",
        r"\device\floppy",
    ]
    .iter()
    .filter_map(|start| lower.strip_prefix(start))
    .any(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether the path `path` is on another computer's drive by `table`: its
/// drive letter's device is not known local, or its type is remote or not
/// known. A path without a drive letter is judged by its text elsewhere.
pub(crate) fn names_another_computer(table: &dyn Table, path: &Path) -> bool {
    table.marked_remote(path)
        || drive_letter(path).is_some_and(|letter| classify(table, letter) == Kind::Remote)
}

/// The stand-in table unit tests put in place, for the whole test process
/// (each test runs in its own).
#[cfg(test)]
static STAND_IN: std::sync::Mutex<Option<std::sync::Arc<dyn Table>>> = std::sync::Mutex::new(None);

/// [`names_another_computer`] by Windows' own table; in unit tests by the
/// stand-in put in place (`StandIn`), else no drive is another
/// computer's, so no real drive is ever asked about.
pub(crate) fn on_another_computer(path: &Path) -> bool {
    #[cfg(test)]
    {
        let stand_in = STAND_IN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        stand_in.is_some_and(|table| names_another_computer(table.as_ref(), path))
    }
    #[cfg(not(test))]
    {
        names_another_computer(&System, path)
    }
}

/// Whether `path`'s drive letter has no device in `table` now. A
/// remembered network drive that is not connected can be such a letter, and
/// touching it would make Windows reconnect it (and sign in), so such a path
/// is answered from its text only, never touched.
pub(crate) fn has_no_device(table: &dyn Table, path: &Path) -> bool {
    drive_letter(path).is_some_and(|letter| table.target(letter).is_none())
}

/// [`has_no_device`] by Windows' own table; in unit tests by the stand-in
/// put in place, else never.
pub(crate) fn without_device(path: &Path) -> bool {
    #[cfg(test)]
    {
        let stand_in = STAND_IN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        stand_in.is_some_and(|table| has_no_device(table.as_ref(), path))
    }
    #[cfg(not(test))]
    {
        cfg!(windows) && has_no_device(&System, path)
    }
}

/// A stand-in table put in place for the rest of a unit test, until
/// dropped.
#[cfg(test)]
pub(crate) struct StandIn;

#[cfg(test)]
impl StandIn {
    /// Puts `table` in place.
    pub(crate) fn put(table: std::sync::Arc<dyn Table>) -> Self {
        *STAND_IN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(table);
        Self
    }
}

#[cfg(test)]
impl Drop for StandIn {
    fn drop(&mut self) {
        *STAND_IN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

/// The drive letter `path` starts with, in capitals.
pub(crate) fn drive_letter(path: &Path) -> Option<char> {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(char::from(letter.to_ascii_uppercase()))
            }
            _ => None,
        },
        _ => None,
    }
}

/// What `letter` is, its type asked only once its device is known local.
pub(crate) fn classify(table: &dyn Table, letter: char) -> Kind {
    classify_at(table, letter, 0)
}

/// [`classify`], `depth` letters put on folders deep.
fn classify_at(table: &dyn Table, letter: char, depth: usize) -> Kind {
    let Some(target) = table.target(letter) else {
        return Kind::Absent;
    };
    if let Some(folder) = target.strip_prefix(r"\??\") {
        // A letter put on a folder (`subst`): that folder's drive decides,
        // by the same table.
        return match drive_letter(Path::new(folder)) {
            Some(other) if other != letter && depth < 4 => classify_at(table, other, depth + 1),
            _ => Kind::Remote,
        };
    }
    if !local_device(&target) {
        return Kind::Remote;
    }
    match table.kind(letter) {
        FIXED => Kind::Fixed,
        REMOVABLE | CDROM | RAMDISK => Kind::OtherLocal,
        NO_ROOT_DIR => Kind::Absent,
        _ => Kind::Remote,
    }
}

/// Where a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// On one of this computer's drives: it may be looked at.
    Local,
    /// On another computer, or not known: never touched.
    Remote,
    /// On a drive letter not in use: nothing is there.
    Absent,
}

/// Where the full path `path` is. On Windows a path without a drive letter
/// counts as another computer's; elsewhere every path is local.
pub(crate) fn place_of(table: &dyn Table, path: &Path) -> Place {
    if table.marked_remote(path) {
        return Place::Remote;
    }
    if !cfg!(windows) {
        return Place::Local;
    }
    match drive_letter(path).map(|letter| classify(table, letter)) {
        Some(Kind::Fixed | Kind::OtherLocal) => Place::Local,
        Some(Kind::Absent) => Place::Absent,
        Some(Kind::Remote) | None => Place::Remote,
    }
}

/// This computer's own table.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct System;

#[cfg(windows)]
impl Table for System {
    fn letters(&self) -> Vec<char> {
        #[expect(
            unsafe_code,
            reason = "GetLogicalDrives only returns a bit mask of the drive letters in use"
        )]
        // SAFETY: no arguments, no pointers; it returns the letters as bits.
        let used = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        (b'A'..=b'Z')
            .filter(|letter| used & (1u32 << (letter - b'A')) != 0)
            .map(char::from)
            .collect()
    }

    fn target(&self, letter: char) -> Option<String> {
        use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
        let name: Vec<u16> = format!("{letter}:").encode_utf16().chain([0]).collect();
        let mut buffer = vec![0u16; 4096];
        let size = u32::try_from(buffer.len()).ok()?;
        #[expect(
            unsafe_code,
            reason = "QueryDosDeviceW reads Windows' table of device names into a buffer"
        )]
        // SAFETY: `name` ends with a nul; `buffer` holds `size` u16s.
        let written = unsafe { QueryDosDeviceW(name.as_ptr(), buffer.as_mut_ptr(), size) };
        if written == 0 {
            return None;
        }
        let first: Vec<u16> = buffer
            .iter()
            .take_while(|unit| **unit != 0)
            .copied()
            .collect();
        Some(String::from_utf16_lossy(&first))
    }

    fn kind(&self, letter: char) -> u32 {
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
        #[expect(
            unsafe_code,
            reason = "GetDriveTypeW reads a drive's type from Windows' table of drives"
        )]
        // SAFETY: `root` ends with a nul.
        unsafe {
            GetDriveTypeW(root.as_ptr())
        }
    }
}

#[cfg(not(windows))]
impl Table for System {
    fn letters(&self) -> Vec<char> {
        Vec::new()
    }

    fn target(&self, _: char) -> Option<String> {
        None
    }

    fn kind(&self, _: char) -> u32 {
        0
    }
}

/// A made-up table for unit tests: no real drive is ever asked about.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct Fake {
    /// Each letter in use: its device text, its type and its root.
    pub(crate) drives: Vec<(char, Option<String>, u32, PathBuf)>,
    /// The letters whose type was asked.
    pub(crate) asked: std::sync::Mutex<Vec<char>>,
    /// The roots probed.
    pub(crate) probed: std::sync::Mutex<Vec<PathBuf>>,
    /// Roots that take 3 seconds to answer.
    pub(crate) slow: Vec<PathBuf>,
    /// Real local folders this table puts on another computer's drive
    /// (Windows makes no link to a drive that is not there).
    pub(crate) remote_folders: Vec<PathBuf>,
}

#[cfg(test)]
impl Fake {
    /// Only the temporary folder's drive, fixed and local.
    pub(crate) fn here() -> Self {
        let temp = std::env::temp_dir();
        let letter = drive_letter(&temp).unwrap_or('C');
        Self {
            drives: vec![(
                letter,
                Some(r"\Device\HarddiskVolume3".to_owned()),
                FIXED,
                PathBuf::from(format!("{letter}:\\")),
            )],
            ..Self::default()
        }
    }

    /// A drive letter this table has no device for.
    pub(crate) fn no_device_letter(&self) -> char {
        ['Q', 'R', 'P']
            .into_iter()
            .find(|letter| self.find(*letter).is_none())
            .unwrap_or('O')
    }

    fn find(&self, letter: char) -> Option<&(char, Option<String>, u32, PathBuf)> {
        self.drives.iter().find(|drive| drive.0 == letter)
    }
}

#[cfg(test)]
impl Table for Fake {
    fn letters(&self) -> Vec<char> {
        self.drives.iter().map(|drive| drive.0).collect()
    }

    fn target(&self, letter: char) -> Option<String> {
        self.find(letter).and_then(|drive| drive.1.clone())
    }

    fn kind(&self, letter: char) -> u32 {
        self.asked.lock().unwrap().push(letter);
        self.find(letter).map_or(NO_ROOT_DIR, |drive| drive.2)
    }

    fn root(&self, letter: char) -> PathBuf {
        self.find(letter).map_or_else(
            || PathBuf::from(format!("{letter}:\\")),
            |drive| drive.3.clone(),
        )
    }

    fn answers(&self, root: &Path) -> bool {
        self.probed.lock().unwrap().push(root.to_path_buf());
        if self.slow.iter().any(|slow| slow == root) {
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        std::fs::read_dir(root).is_ok()
    }

    fn marked_remote(&self, path: &Path) -> bool {
        self.remote_folders
            .iter()
            .any(|folder| path.starts_with(folder))
    }
}

#[cfg(test)]
#[path = "drives-tests.rs"]
mod tests;
