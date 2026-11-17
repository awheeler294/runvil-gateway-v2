//! The Runvil Gateway executable, `runvil-gateway`.
//!
//! Sprint 1 of the plan (PLAN.md) builds its behavior. For now it works out
//! every folder and file it would use, runs the test safeguard on them in
//! test builds, prints them and exits.
//!
//! The test safeguard (R-41) is compiled in exactly when debug assertions are
//! on: every `cargo build`, `cargo test` and `cargo nextest run` build, so no
//! test has to ask for it, and never `cargo build --release`, so users never
//! get it.

mod startup;

use std::process::ExitCode;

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
    let places = match Places::from_env(|name| std::env::var_os(name)) {
        Ok(places) => places,
        Err(error) => {
            eprintln!("runvil-gateway: {error}");
            return ExitCode::FAILURE;
        }
    };
    #[cfg(debug_assertions)]
    if let Err(refusal) =
        safeguard::System::current().and_then(|system| safeguard::check(&places.all(), &system))
    {
        eprintln!("{refusal}");
        return ExitCode::FAILURE;
    }
    println!("runvil-gateway: start-up is not built yet; it would use:");
    for place in places.all() {
        println!("  {}: {}", place.name, place.path.display());
    }
    ExitCode::SUCCESS
}
