//! The Runvil Gateway executable, `runvil-gateway`.
//!
//! It serves Runvil Workshop and other programs on a loopback port it
//! publishes in `<home>/.runvil/run/gateway.json`. The start-up order is in
//! [`startup`].
//!
//! The test safeguard (R-41) is compiled in exactly when debug assertions are
//! on: every `cargo build`, `cargo test` and `cargo nextest run` build, so no
//! test has to ask for it, and never `cargo build --release`, so users never
//! get it. It runs before anything else.

mod discovery;
mod http;
mod log;
mod settings;
mod startup;

use std::io::Write as _;
use std::process::ExitCode;

use discovery::InstanceLock;
use startup::cli::{self, Asked};
use startup::places::Places;
#[cfg(debug_assertions)]
use startup::safeguard;

// `dirs` serves only the safeguard; naming it here keeps Cargo from calling
// it unused in release builds.
#[cfg(not(debug_assertions))]
use dirs as _;

#[cfg(all(test, not(debug_assertions)))]
compile_error!("test builds need debug assertions on, so the test safeguard (R-41) is compiled in");

/// Program entry point.
fn main() -> ExitCode {
    let places = Places::from_env(|name| std::env::var_os(name));
    #[cfg(debug_assertions)]
    {
        let checked = match &places {
            Ok(places) => safeguard::System::current()
                .and_then(|system| safeguard::check(&places.all(), &system))
                .map_err(|refusal| refusal.to_string()),
            Err(error) => Err(format!("{}: {error}", safeguard::MESSAGE_START)),
        };
        if let Err(refusal) = checked {
            say(&refusal);
            return ExitCode::FAILURE;
        }
    }
    if let Asked::Exit(code) = cli::read(std::env::args_os()) {
        return code;
    }
    let places = match places {
        Ok(places) => places,
        Err(error) => {
            say(&format!("{}: {error}", cli::PROGRAM));
            return ExitCode::FAILURE;
        }
    };
    let claim = startup::claim(&places);
    let (subscriber, warning) = claim
        .sink
        .subscriber(std::env::var("RUST_LOG").ok().as_deref());
    #[expect(
        clippy::disallowed_methods,
        reason = "the program's entry point installs the one log subscriber"
    )]
    if tracing::subscriber::set_global_default(subscriber).is_err() {
        say(&format!("{}: logging could not be started", cli::PROGRAM));
    }
    for note in claim.notes.iter().chain(&warning) {
        tracing::warn!("{note}");
    }
    match claim.lock {
        Ok(InstanceLock::Held(lock)) => startup::serve(&places, lock, &claim.sink.secrets()),
        Ok(InstanceLock::HeldElsewhere) => {
            tracing::info!(
                "another Gateway holds {}; this launch does not serve",
                places.instance_lock.display()
            );
            ExitCode::FAILURE
        }
        Err(error) => {
            tracing::error!("runvil-gateway failed: {}", startup::causes(&error));
            ExitCode::FAILURE
        }
    }
}

/// Writes `line` to standard error. A failure is ignored: standard error
/// may be missing or a closed pipe, and there is nowhere else to say it.
fn say(line: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "{line}");
    let _ = stderr.flush();
}
