//! Telling one process from another for the record of model servers
//! (S-1.14, S-1.15): a process's start time in seconds since the Unix
//! epoch and the path of the program it runs, read through a handle that
//! keeps the process from being replaced while it is open, so a process is
//! only ever ended through the same handle it was checked through.
//!
//! On Windows only; elsewhere (stage 6) nothing can be read, so every start
//! time is 0 (unknown) and no process is ever found or ended.

use std::path::PathBuf;
use std::process::Child;
use std::time::Instant;

/// Seconds between 1601-01-01 (Windows file times) and 1970-01-01.
#[cfg(windows)]
const EPOCH_GAP: u64 = 11_644_473_600;

/// The Gateway's own process id and start time (0 when unknown).
pub(crate) fn own() -> (u32, u64) {
    (std::process::id(), own_started())
}

/// When the Gateway's own process started.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "reading the process's start time is a Windows call"
)]
fn own_started() -> u64 {
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the pseudo handle of the current process needs no closing.
    start_of(unsafe { GetCurrentProcess() })
}

/// When the Gateway's own process started: unknown here.
#[cfg(not(windows))]
fn own_started() -> u64 {
    0
}

/// When `child` started, 0 when unknown.
#[cfg(windows)]
pub(crate) fn started(child: &Child) -> u64 {
    use std::os::windows::io::AsRawHandle as _;
    start_of(child.as_raw_handle())
}

/// When `child` started: unknown here.
#[cfg(not(windows))]
pub(crate) fn started(_child: &Child) -> u64 {
    0
}

/// The start time of the process behind `handle`, 0 when unknown.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "reading a process's start time is a Windows call"
)]
fn start_of(handle: windows_sys::Win32::Foundation::HANDLE) -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: `handle` is open for the call; the four times are ours.
    let read = unsafe {
        GetProcessTimes(
            handle,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    };
    if read == 0 {
        return 0;
    }
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    (ticks / 10_000_000).saturating_sub(EPOCH_GAP)
}

/// Whether a process with id `pid` is running (S-1.16): one that cannot be
/// opened for lack of rights still runs.
#[cfg(windows)]
#[expect(unsafe_code, reason = "opening a process is a Windows call")]
pub(crate) fn is_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: a plain call; a null handle means it failed.
    let handle = unsafe { OpenProcess(rights, 0, pid) };
    if handle.is_null() {
        // SAFETY: a plain call, right after the failed open.
        return unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
    }
    !Running { handle }.has_exited()
}

/// Whether a process with id `pid` is running: nothing can be read here,
/// so every process counts as running and nothing is removed.
#[cfg(not(windows))]
pub(crate) fn is_running(_pid: u32) -> bool {
    true
}

/// A running process, held open by its handle (closed when dropped).
#[derive(Debug)]
pub(crate) struct Running {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

impl Running {
    /// The process `pid`, if one with that id is running and can be opened
    /// to read and, when `to_end`, to end it.
    #[cfg(windows)]
    #[expect(unsafe_code, reason = "opening a process is a Windows call")]
    pub(crate) fn open(pid: u32, to_end: bool) -> Option<Self> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        };
        let mut rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        if to_end {
            rights |= PROCESS_TERMINATE;
        }
        // SAFETY: a plain call; a null handle means it failed.
        let handle = unsafe { OpenProcess(rights, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let process = Self { handle };
        (!process.has_exited()).then_some(process)
    }

    /// No process can be opened here.
    #[cfg(not(windows))]
    pub(crate) fn open(_pid: u32, _to_end: bool) -> Option<Self> {
        None
    }

    /// When it started, 0 when unknown.
    #[cfg(windows)]
    pub(crate) fn started(&self) -> u64 {
        start_of(self.handle)
    }

    /// When it started: unknown here.
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "matches Windows method signature")]
    pub(crate) fn started(&self) -> u64 {
        0
    }

    /// The full path of the program it runs, when it can be read.
    #[cfg(windows)]
    #[expect(unsafe_code, reason = "reading a process's program is a Windows call")]
    pub(crate) fn program(&self) -> Option<PathBuf> {
        use std::os::windows::ffi::OsStringExt as _;
        use windows_sys::Win32::System::Threading::{
            PROCESS_NAME_WIN32, QueryFullProcessImageNameW,
        };
        let mut buffer = vec![0u16; 32_768];
        let mut size = u32::try_from(buffer.len()).ok()?;
        // SAFETY: the handle is open; `buffer` holds `size` characters.
        let read = unsafe {
            QueryFullProcessImageNameW(
                self.handle,
                PROCESS_NAME_WIN32,
                buffer.as_mut_ptr(),
                &raw mut size,
            )
        };
        if read == 0 {
            return None;
        }
        buffer.truncate(usize::try_from(size).ok()?);
        Some(PathBuf::from(std::ffi::OsString::from_wide(&buffer)))
    }

    /// Its program: unknown here.
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "matches Windows method signature")]
    pub(crate) fn program(&self) -> Option<PathBuf> {
        None
    }

    /// Whether it has exited.
    #[cfg(windows)]
    #[expect(unsafe_code, reason = "waiting on a process is a Windows call")]
    pub(crate) fn has_exited(&self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        // SAFETY: the handle is open; a zero wait only looks.
        unsafe { WaitForSingleObject(self.handle, 0) != WAIT_TIMEOUT }
    }

    /// Whether it has exited: always, here.
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "matches Windows method signature")]
    pub(crate) fn has_exited(&self) -> bool {
        true
    }

    /// Ends it at once, through this handle.
    #[cfg(windows)]
    #[expect(unsafe_code, reason = "ending a process is a Windows call")]
    pub(crate) fn end(&self) {
        use windows_sys::Win32::System::Threading::TerminateProcess;
        // SAFETY: the handle is open with the right to end the process.
        unsafe { TerminateProcess(self.handle, 1) };
    }

    /// Ends nothing here.
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "matches Windows method signature")]
    pub(crate) fn end(&self) {}

    /// Waits until it has exited or `deadline` passes; whether it exited.
    pub(crate) fn wait_until(&self, deadline: Instant) -> bool {
        loop {
            if self.has_exited() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

#[cfg(windows)]
impl Drop for Running {
    #[expect(unsafe_code, reason = "closing a handle is a Windows call")]
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        // SAFETY: the handle is this value's own and closed once.
        unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(test)]
#[path = "identity-tests.rs"]
mod tests;
