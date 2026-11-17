//! The outside-only rule: `gateway-conformance` tests the Gateway only from
//! outside, so it must not depend on the `gateway` crate, directly or
//! through another crate, as a normal, dev or build dependency.

use std::path::Path;
use std::process::Command;

/// The crate that must stay outside.
pub(crate) const CONFORMANCE: &str = "gateway-conformance";

/// The crate it must not depend on.
pub(crate) const GATEWAY: &str = "gateway";

/// Checks the workspace at `root` with `cargo tree`.
pub(crate) fn outside_only(root: &Path) -> Vec<String> {
    let output = Command::new(env!("CARGO"))
        .arg("tree")
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .args(["--package", CONFORMANCE])
        .args(["--edges", "normal,dev,build"])
        .args(["--target", "all", "--all-features", "--prefix", "none"])
        .args(["--locked", "--offline"])
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => return vec![format!("cannot run cargo tree: {error}")],
    };
    if !output.status.success() {
        return vec![format!(
            "cargo tree for {CONFORMANCE} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )];
    }
    let tree = String::from_utf8_lossy(&output.stdout);
    let depends = tree
        .lines()
        .any(|line| line.split_whitespace().next() == Some(GATEWAY));
    if depends {
        vec![format!(
            "{CONFORMANCE} depends on the {GATEWAY} crate (directly or through another crate); it must test the Gateway only from outside"
        )]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::outside_only;
    use crate::fixture::Fixture;

    fn workspace(fixture: &Fixture, middle_deps: &str, conformance_deps: &str) {
        fixture
            .write(
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
            )
            .write(
                "crates/gateway/Cargo.toml",
                "[package]\nname = \"gateway\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            )
            .write("crates/gateway/src/lib.rs", "")
            .write(
                "crates/middle/Cargo.toml",
                &format!(
                    "[package]\nname = \"middle\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{middle_deps}"
                ),
            )
            .write("crates/middle/src/lib.rs", "")
            .write(
                "crates/gateway-conformance/Cargo.toml",
                &format!(
                    "[package]\nname = \"gateway-conformance\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{conformance_deps}"
                ),
            )
            .write("crates/gateway-conformance/src/lib.rs", "");
        let status = std::process::Command::new(env!("CARGO"))
            .args(["generate-lockfile", "--offline", "--quiet"])
            .current_dir(fixture.root())
            .status()
            .unwrap();
        assert!(status.success(), "cargo generate-lockfile failed");
    }

    const ON_GATEWAY: &str = "gateway = { path = \"../gateway\" }\n";
    const ON_MIDDLE: &str = "middle = { path = \"../middle\" }\n";

    #[test]
    fn fails_when_the_lock_file_is_out_of_date() {
        let fixture = Fixture::new("outside-stale");
        workspace(&fixture, "", "");
        fixture.write(
            "crates/gateway-conformance/Cargo.toml",
            &format!(
                "[package]\nname = \"gateway-conformance\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\n{ON_MIDDLE}"
            ),
        );
        let problems = outside_only(fixture.root());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("cargo tree for gateway-conformance failed"),
            "{problems:?}"
        );
    }

    #[test]
    fn passes_without_the_gateway() {
        let fixture = Fixture::new("outside-clean");
        workspace(&fixture, "", &format!("[dependencies]\n{ON_MIDDLE}"));
        assert!(outside_only(fixture.root()).is_empty());
    }

    #[test]
    fn fails_on_each_kind_of_dependency() {
        for (middle, conformance) in [
            (String::new(), format!("[dependencies]\n{ON_GATEWAY}")),
            (String::new(), format!("[dev-dependencies]\n{ON_GATEWAY}")),
            (String::new(), format!("[build-dependencies]\n{ON_GATEWAY}")),
            (
                format!("[dependencies]\n{ON_GATEWAY}"),
                format!("[dev-dependencies]\n{ON_MIDDLE}"),
            ),
            (
                format!("[target.'cfg(unix)'.dependencies]\n{ON_GATEWAY}"),
                format!("[dependencies]\n{ON_MIDDLE}"),
            ),
        ] {
            let fixture = Fixture::new("outside-bad");
            workspace(&fixture, &middle, &conformance);
            let problems = outside_only(fixture.root());
            assert_eq!(problems.len(), 1, "{middle} / {conformance}: {problems:?}");
            assert!(
                problems[0].contains("depends on the gateway crate"),
                "{problems:?}"
            );
        }
    }

    #[test]
    fn fails_when_the_conformance_crate_is_missing() {
        let fixture = Fixture::new("outside-missing");
        fixture.write(
            "Cargo.toml",
            "[package]\nname = \"alone\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        fixture.write("src/lib.rs", "");
        let problems = outside_only(fixture.root());
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("cargo tree for gateway-conformance failed"),
            "{problems:?}"
        );
    }
}
