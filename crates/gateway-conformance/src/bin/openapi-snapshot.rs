//! Fetches the Gateway's OpenAPI document (E-2.1) for `cargo xtask docs`,
//! which keeps the committed copy `docs/openapi.json` (E-2.5).
//!
//! Usage: `openapi-snapshot <file>`. It starts the test build of the
//! Gateway in a [`TestHome`] of its own, exactly as the conformance tests
//! do, asks `GET /openapi.json` with the key, stops the Gateway by its
//! handle, removes the test folder and checks it is gone, then writes the
//! answer's body to `<file>` as it came. On any failure it prints the
//! reason to standard error and exits with failure, still stopping the
//! Gateway and removing the folder.

use std::process::ExitCode;

use gateway_conformance::discovery::start_live;
use gateway_conformance::http::{PAGE_FILE_LIMIT, request_within};
use gateway_conformance::{GatewayCommand, HarnessError, TestHome};

/// The document's body, fetched from a Gateway of its own.
fn fetch() -> Result<Vec<u8>, String> {
    let home = TestHome::new("openapi-snapshot").map_err(|error| error.to_string())?;
    let started = start_live(&home, GatewayCommand::new(&home));
    let answer = match started {
        Ok((gateway, found)) => {
            let answer = request_within(
                found.port,
                "GET",
                "/openapi.json",
                &[&found.bearer()],
                PAGE_FILE_LIMIT,
            );
            let stopped = gateway.kill().map(|_| ());
            answer.and_then(|answer| stopped.map(|()| answer))
        }
        Err(error) => Err(error),
    };
    let removed = home.remove();
    let answer = answer.map_err(|error: HarnessError| error.to_string())?;
    removed.map_err(|error| error.to_string())?;
    if answer.status != 200 {
        return Err(format!(
            "GET /openapi.json answered {}: {}",
            answer.status,
            answer.text()
        ));
    }
    Ok(answer.body)
}

fn main() -> ExitCode {
    let Some(file) = std::env::args_os().nth(1) else {
        eprintln!("usage: openapi-snapshot <file>");
        return ExitCode::FAILURE;
    };
    let written = fetch().and_then(|body| {
        std::fs::write(&file, body).map_err(|error| {
            format!(
                "cannot write {}: {error}",
                std::path::Path::new(&file).display()
            )
        })
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}
