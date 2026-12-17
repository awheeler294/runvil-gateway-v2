//! What a test needs to know about a process it can see: when it started,
//! as the Gateway's record of model servers holds it, in whole seconds since
//! the Unix epoch. Read only: through Windows PowerShell's `Get-Process` on
//! Windows and `/proc` on Linux (no `unsafe` code in this crate); nothing
//! here stops a process.

#[cfg(any(windows, target_os = "linux"))]
use std::process::{Command, Stdio};

/// When each process of `pids` started, in whole seconds since the Unix
/// epoch, in order; `None` for one that cannot be read (no such process, or
/// on an unsupported platform).
#[must_use]
pub fn started_seconds_of(pids: &[u32]) -> Vec<Option<u64>> {
    #[cfg(windows)]
    {
        powershell_started_seconds(pids)
    }
    #[cfg(target_os = "linux")]
    {
        pids.iter().map(|&pid| linux_started_seconds(pid)).collect()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        pids.iter().map(|_| None).collect()
    }
}

/// When process `pid` started ([`started_seconds_of`]).
#[must_use]
pub fn started_seconds(pid: u32) -> Option<u64> {
    started_seconds_of(&[pid]).pop().flatten()
}

#[cfg(windows)]
fn powershell_started_seconds(pids: &[u32]) -> Vec<Option<u64>> {
    use std::fmt::Write as _;

    let mut script = String::from("$ErrorActionPreference = 'SilentlyContinue';");
    for pid in pids {
        let _ = write!(
            script,
            " $p = Get-Process -Id {pid}; if ($p) {{ ([DateTimeOffset]$p.StartTime).ToUnixTimeSeconds() }} else {{ 'none' }};"
        );
    }
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok();
    let text = output.map_or_else(String::new, |output| {
        String::from_utf8_lossy(&output.stdout).into_owned()
    });
    let mut lines = text.lines().map(|line| line.trim().parse::<u64>().ok());
    pids.iter().map(|_| lines.next().flatten()).collect()
}

#[cfg(target_os = "linux")]
fn clock_ticks() -> u64 {
    use std::sync::OnceLock;

    static TICKS: OnceLock<u64> = OnceLock::new();
    *TICKS.get_or_init(|| {
        Command::new("getconf")
            .arg("CLK_TCK")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .and_then(|text| text.trim().parse::<u64>().ok())
            .filter(|ticks| *ticks > 0)
            .unwrap_or(100)
    })
}

#[cfg(target_os = "linux")]
fn linux_started_seconds(pid: u32) -> Option<u64> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&stat);
    let close = stat.rfind(')')?;
    let rest = stat.get(close + 1..)?;
    let start_ticks: u64 = rest.split_whitespace().nth(19)?.parse().ok()?;
    let proc_stat = std::fs::read_to_string("/proc/stat").ok()?;
    let btime = proc_stat.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        if words.next() != Some("btime") {
            return None;
        }
        words.next()?.parse::<u64>().ok()
    })?;
    let ticks = clock_ticks();
    (ticks > 0).then(|| btime.saturating_add(start_ticks / ticks))
}
