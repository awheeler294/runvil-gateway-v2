//! Pure parsers for Linux `/proc` text files (`stat`, `status`, `statm`,
//! and the `btime` line of `/proc/stat`). No OS calls or `unsafe` here, so
//! the unit tests run on every platform.

#![cfg_attr(
    not(any(target_os = "linux", test)),
    expect(
        dead_code,
        reason = "the /proc parsers are used only on Linux; their unit tests run everywhere"
    )
)]

use std::path::{Path, PathBuf};

/// State and start time decoded from `/proc/<pid>/stat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stat {
    /// The one-letter process state (field 3), such as `R`, `S`, or `Z`.
    pub(super) state: char,
    /// Start time in clock ticks since boot (field 22).
    pub(super) start_ticks: u64,
}

impl Stat {
    /// Whether the process has ended and only awaits reaping (zombie `Z`
    /// or dead `X`/`x`).
    #[must_use]
    pub(super) const fn exited(&self) -> bool {
        matches!(self.state, 'Z' | 'X' | 'x')
    }
}

/// Reads a `/proc/<pid>/stat` line. `comm` may contain spaces,
/// parentheses and newlines, so the state is taken after its *last* `')'`.
#[must_use]
pub(super) fn parse_stat(text: &str) -> Option<Stat> {
    let close = text.rfind(')')?;
    let open = text.find('(')?;
    if open >= close {
        return None;
    }
    let mut fields = text.get(close + 1..)?.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let start_ticks = fields.nth(18)?.parse().ok()?;
    Some(Stat { state, start_ticks })
}

/// Reads the `btime <seconds>` line of `/proc/stat`.
#[must_use]
pub(super) fn parse_btime(text: &str) -> Option<u64> {
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("btime") {
            continue;
        }
        return words.next()?.parse().ok();
    }
    None
}

/// Reads `VmRSS:` from `/proc/<pid>/status`, in bytes.
#[must_use]
pub(super) fn parse_status_rss(text: &str) -> Option<u64> {
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("VmRSS:") else {
            continue;
        };
        let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
        return kib.checked_mul(1024);
    }
    None
}

/// Reads the resident field of `/proc/<pid>/statm`, in pages.
#[must_use]
pub(super) fn parse_statm_rss(text: &str) -> Option<u64> {
    text.split_whitespace().nth(1)?.parse().ok()
}

/// Unix-epoch start time in whole seconds from a boot time, a process's
/// start time in clock ticks, and the number of clock ticks per second; `0`
/// when either the boot time or the tick rate is unknown.
#[must_use]
pub(super) const fn started_secs(btime: u64, start_ticks: u64, clock_ticks: u64) -> u64 {
    if btime == 0 || clock_ticks == 0 {
        return 0;
    }
    btime.saturating_add(start_ticks / clock_ticks)
}

/// Removes the `" (deleted)"` suffix Linux appends to `/proc/<pid>/exe`
/// when the executable has been unlinked.
#[must_use]
pub(super) fn strip_deleted_suffix(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    match text.strip_suffix(" (deleted)") {
        Some(clean) => PathBuf::from(clean),
        None => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_btime, parse_stat, parse_statm_rss, parse_status_rss, started_secs,
        strip_deleted_suffix,
    };
    use std::fmt::Write as _;
    use std::path::Path;

    /// Builds a `/proc/<pid>/stat` line with `comm`, `state` and
    /// `start_ticks`, keeping the rest of the fields well formed.
    fn stat_line(comm: &str, state: char, start_ticks: u64) -> String {
        let mut line = format!("4242 ({comm}) {state}");
        // Fields 4 through 21: ppid, pgrp, session, tty_nr, tpgid, flags,
        // minflt, cminflt, majflt, cmajflt, utime, stime, cutime, cstime,
        // priority, nice, num_threads, itrealvalue.
        for value in 1..=18 {
            let _ = write!(line, " {value}");
        }
        let _ = writeln!(line, " {start_ticks} 0 0");
        line
    }

    #[test]
    fn stat_finds_state_and_start_after_a_comm_with_spaces_parentheses_and_newlines() {
        let line = stat_line("my (weird)\nbin", 'S', 987_654);
        let stat = parse_stat(&line).unwrap();
        assert_eq!(stat.state, 'S');
        assert_eq!(stat.start_ticks, 987_654);
        assert!(!stat.exited());
    }

    #[test]
    fn stat_marks_zombie_and_dead_states_as_exited() {
        for state in ['Z', 'X', 'x'] {
            let stat = parse_stat(&stat_line("p", state, 10)).unwrap();
            assert!(stat.exited(), "{state}");
        }
        for state in ['R', 'S', 'D', 'T'] {
            let stat = parse_stat(&stat_line("p", state, 10)).unwrap();
            assert!(!stat.exited(), "{state}");
        }
    }

    #[test]
    fn stat_rejects_malformed_lines() {
        assert!(parse_stat("").is_none());
        assert!(parse_stat("4242 (p)").is_none());
        assert!(parse_stat("4242 (p) S 1 2 3").is_none());
        assert!(parse_stat(") S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19").is_none());
        assert!(parse_stat("4242 (p) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 x").is_none());
    }

    #[test]
    fn btime_reads_only_the_btime_line() {
        let text = "cpu 1 2 3 4\nctxt 9\nbtime 1700000000\nprocesses 5\n";
        assert_eq!(parse_btime(text), Some(1_700_000_000));
        assert_eq!(parse_btime("cpu 1 2 3\n"), None);
        assert_eq!(parse_btime("btime not-a-number\n"), None);
        assert_eq!(parse_btime("btime\t42\n"), Some(42));
    }

    #[test]
    fn status_rss_reads_vmrss_in_bytes() {
        let text = "Name:\tllama-server\nVmHWM:\t  4096 kB\nVmRSS:\t  2048 kB\nThreads:\t4\n";
        assert_eq!(parse_status_rss(text), Some(2048 * 1024));
        assert_eq!(parse_status_rss("VmRSS:\t0 kB\n"), Some(0));
        assert_eq!(parse_status_rss("Name:\tm\n"), None);
        assert_eq!(parse_status_rss("VmRSS:\tnot-a-number kB\n"), None);
    }

    #[test]
    fn statm_rss_reads_resident_pages() {
        assert_eq!(parse_statm_rss("1234 56 7 8 0 9 0\n"), Some(56));
        assert_eq!(parse_statm_rss("1234\n"), None);
        assert_eq!(parse_statm_rss("1234 x 7\n"), None);
    }

    #[test]
    fn started_secs_adds_ticks_to_btime_and_handles_unknowns() {
        assert_eq!(started_secs(1_700_000_000, 250, 100), 1_700_000_002);
        assert_eq!(started_secs(1_700_000_000, 0, 100), 1_700_000_000);
        assert_eq!(started_secs(0, 250, 100), 0);
        assert_eq!(started_secs(1_700_000_000, 250, 0), 0);
    }

    #[test]
    fn deleted_executable_suffix_is_stripped() {
        assert_eq!(
            strip_deleted_suffix(Path::new("/tmp/llama-server (deleted)")),
            Path::new("/tmp/llama-server")
        );
        assert_eq!(
            strip_deleted_suffix(Path::new("/opt/llama-server")),
            Path::new("/opt/llama-server")
        );
        assert_eq!(
            strip_deleted_suffix(Path::new("relative (deleted) name")),
            Path::new("relative (deleted) name")
        );
    }
}
