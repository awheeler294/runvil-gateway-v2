//! Architecture checks for the workspace.
//!
//! The checks run as ordinary tests (`cargo test -p xtask`), and
//! `cargo xtask tidy` prints the same report. Milestone 0.2 adds them.

/// The report `cargo xtask tidy` prints.
fn report() -> &'static str {
    "no checks yet"
}

/// Program entry point: prints the report.
fn main() {
    println!("{}", report());
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_report_is_not_empty() {
        assert!(!super::report().is_empty());
    }
}
