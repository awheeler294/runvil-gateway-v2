//! A model server's resident memory while it loads (S-1.11): on Windows its
//! working set, read through its own process handle. Elsewhere it is not
//! read yet (Linux and macOS are later stages).

use std::process::Child;

/// The resident memory of `child` in bytes, when it can be read.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "reading a process's memory counters is a Windows call"
)]
pub(crate) fn resident(child: &Child) -> Option<u64> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    // SAFETY: the handle is the child's own and stays open while `child`
    // lives; `counters` is ours and `size` bytes long.
    let read = unsafe { K32GetProcessMemoryInfo(child.as_raw_handle(), &raw mut counters, size) };
    (read != 0).then(|| u64::try_from(counters.WorkingSetSize).unwrap_or(u64::MAX))
}

/// The resident memory of `child`: not read on this system yet.
#[cfg(not(windows))]
pub(crate) fn resident(_child: &Child) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::resident;

    #[test]
    #[cfg(windows)]
    fn s1_11_a_running_programs_resident_memory_is_read() {
        let mut child = Command::new("cmd")
            .args(["/C", "ping -n 3 127.0.0.1 >NUL"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let bytes = resident(&child);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(bytes.is_some_and(|bytes| bytes > 0), "{bytes:?}");
    }
}
