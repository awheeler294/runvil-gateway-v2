//! Starts one Gateway for one browser test (R-72; `web/tests`), with this
//! crate's harness: a [`TestHome`] of its own, the test environment, the
//! place check and the executable's test safeguard, exactly as the Rust
//! conformance tests start one.
//!
//! Usage: `browser-gateway <test name>`. Once the Gateway is live it prints
//! one line of JSON, `{"port", "api_key", "pid", "root"}`, then waits. When
//! its standard input ends or gets a line, it stops the Gateway by its
//! handle, removes the test folder and checks it is gone, prints
//! `{"stopped": true}` and exits with success. On any failure it prints the
//! reason to standard error and exits with failure, still stopping the
//! Gateway and removing the folder.
//!
//! It works in two processes, so that an interrupted test run leaves
//! nothing behind. The browser tests run in Node.js, which on Windows puts
//! the programs it starts in a job object that ends them, outright, when
//! Node.js ends; their own children are left out of that job. So the
//! program Node.js starts is only a relay: it starts a copy of itself with
//! `--serve`, which does the work above, and passes the copy's output out
//! and the end of its own input in. If the relay is ended outright, the
//! copy's input ends with it, and the copy cleans up.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, ExitCode, Stdio};

use gateway_conformance::discovery::start_live;
use gateway_conformance::{GatewayCommand, HarnessError, TestHome};

/// The flag that makes this program the copy that serves.
const SERVE: &str = "--serve";

/// Writes one line to standard output at once.
fn say(line: &str) -> Result<(), HarnessError> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")
        .and_then(|()| out.flush())
        .map_err(|source| HarnessError::Io {
            action: "write to",
            path: "standard output".into(),
            source,
        })
}

/// Runs the Gateway until standard input ends or gets a line, then cleans
/// up.
fn serve(test_name: &str) -> Result<(), HarnessError> {
    let home = TestHome::new(test_name)?;
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home))?;
    let ready = serde_json::json!({
        "port": found.port,
        "api_key": found.api_key,
        "pid": found.pid,
        "root": home.root().to_string_lossy(),
    });
    // A relay that is gone cannot read this; the clean-up still happens.
    let said = say(&ready.to_string());
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    gateway.kill()?;
    home.remove()?;
    said?;
    say(&serde_json::json!({ "stopped": true }).to_string())
}

/// Starts the serving copy, passes its output out and the end of this
/// program's input in, and exits as it does.
fn relay(test_name: &str) -> Result<bool, HarnessError> {
    let exe = std::env::current_exe().map_err(|source| HarnessError::Io {
        action: "find",
        path: "browser-gateway".into(),
        source,
    })?;
    let mut copy = Command::new(&exe)
        .arg(SERVE)
        .arg(test_name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|source| HarnessError::Io {
            action: "start",
            path: exe.clone(),
            source,
        })?;
    let output = copy.stdout.take();
    let passer = std::thread::spawn(move || {
        let Some(output) = output else { return };
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if say(&line).is_err() {
                return;
            }
        }
    });
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    // Closing the copy's input tells it to stop.
    drop(copy.stdin.take());
    let status = copy.wait().map_err(|source| HarnessError::Io {
        action: "wait for",
        path: exe,
        source,
    })?;
    let _ = passer.join();
    Ok(status.success())
}

/// Program entry point.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args.as_slice() {
        [flag, name] if flag == SERVE => serve(name).map(|()| true),
        [name] if name != SERVE => relay(name),
        _ => {
            eprintln!("usage: browser-gateway <test name>");
            return ExitCode::FAILURE;
        }
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("browser-gateway: {error}");
            ExitCode::FAILURE
        }
    }
}
