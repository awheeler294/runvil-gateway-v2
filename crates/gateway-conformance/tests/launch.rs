//! The harness's process handling (REQUIREMENTS R-43): waiting never hangs
//! on output pipes that another process keeps open.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use gateway_conformance::run_program;

    /// How long the helper's grandchild lives.
    const GRANDCHILD_LIFE: Duration = Duration::from_secs(60);

    /// Stops the process this test started, by its process id.
    fn stop_by_pid(pid: u32) {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("taskkill");
            command.args(["/PID", &pid.to_string(), "/F"]);
            command
        } else {
            let mut command = Command::new("kill");
            command.args(["-9", &pid.to_string()]);
            command
        };
        let status = command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "could not stop process {pid}");
    }

    #[test]
    fn waiting_returns_while_a_grandchild_holds_the_output_pipes() {
        let started = Instant::now();
        let finished = run_program(
            Command::new(env!("CARGO_BIN_EXE_pipe-holder")),
            Duration::from_secs(20),
        )
        .unwrap();
        let elapsed = started.elapsed();
        let pid: u32 = finished.stdout.trim().parse().unwrap();
        // Only while it can still be alive, so a reused id is never hit.
        if elapsed + Duration::from_secs(10) < GRANDCHILD_LIFE {
            stop_by_pid(pid);
        }
        assert!(finished.status.success(), "{}", finished.stderr);
        assert!(
            elapsed < Duration::from_secs(10),
            "waiting took {elapsed:?}"
        );
    }
}
