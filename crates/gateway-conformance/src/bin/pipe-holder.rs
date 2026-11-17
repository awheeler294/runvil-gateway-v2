//! A helper for the harness's own tests. Started with no argument, it starts
//! a copy of itself (`grandchild`) that inherits its output pipes and sleeps
//! for a minute, prints that copy's process id, and exits at once. So its
//! output pipes stay open after it has exited.

use std::process::{Command, ExitCode};
use std::time::Duration;

/// Program entry point.
fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("grandchild") {
        std::thread::sleep(Duration::from_secs(60));
        return ExitCode::SUCCESS;
    }
    match std::env::current_exe().and_then(|exe| Command::new(exe).arg("grandchild").spawn()) {
        Ok(grandchild) => {
            println!("{}", grandchild.id());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("pipe-holder: cannot start its grandchild: {error}");
            ExitCode::FAILURE
        }
    }
}
