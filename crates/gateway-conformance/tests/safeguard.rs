//! The test safeguard's own tests (REQUIREMENTS R-41.5), and the harness's
//! folder rules (R-40, R-42). Each starts the built executable from outside.
//!
//! Tests that point one folder at the real place give the Gateway only that
//! place's path; the Gateway must refuse before it touches anything, and the
//! harness itself never looks inside the real places.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use gateway_conformance::{
        CLEARED, Finished, GatewayCommand, HarnessError, TestHome, gateway_exe, gateway_places,
    };

    /// For a Gateway in a proper temporary home.
    const TIMEOUT: Duration = Duration::from_secs(60);
    /// For a Gateway pointed at a real place: it must refuse at once, and a
    /// broken safeguard gets as little time as possible before it is stopped
    /// and the test fails.
    const REFUSAL_DEADLINE: Duration = Duration::from_secs(5);

    /// The test process's own value of a variable: the real place.
    fn real(name: &str) -> Option<OsString> {
        std::env::var_os(name).filter(|value| !value.is_empty())
    }

    fn real_home() -> PathBuf {
        let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        PathBuf::from(real(name).expect("the test process has a home folder"))
    }

    /// The real Hugging Face home, as S-2.17 finds it for the real user.
    fn real_hf_home() -> PathBuf {
        real("HF_HOME").map_or_else(
            || real_home().join(".cache").join("huggingface"),
            PathBuf::from,
        )
    }

    /// The real Hugging Face hub cache, as S-2.17 finds it for the real user.
    fn real_hf_hub() -> PathBuf {
        real("HF_HUB_CACHE").map_or_else(|| real_hf_home().join("hub"), PathBuf::from)
    }

    /// Runs the Gateway, skipping the harness's own place check so the Gateway
    /// judges the places itself, and expects the safeguard to refuse.
    fn expect_refusal(home: &TestHome, command: GatewayCommand<'_>) -> String {
        let Finished { status, stderr, .. } = command
            .skip_place_check_for_safeguard_test()
            .run(REFUSAL_DEADLINE)
            .unwrap();
        assert!(!status.success(), "the Gateway started: {stderr}");
        assert!(!stderr.trim().is_empty(), "no message");
        for line in stderr.lines() {
            assert!(line.starts_with("test safeguard: "), "{line}");
        }
        assert!(
            !home.home().join(".runvil").exists(),
            "the Gateway touched its temporary home before refusing"
        );
        stderr
    }

    #[test]
    fn safeguard_is_on_in_every_test_build() {
        // gateway_exe refuses an executable that starts outside the temporary
        // folder without the safeguard stopping it.
        gateway_exe().unwrap();
        let home = TestHome::new("safeguard_is_on_in_every_test_build").unwrap();
        // The safeguard runs before the command line is read, so a Gateway
        // that only prints its version has passed it.
        let finished = GatewayCommand::new(&home)
            .arg("--version")
            .run(TIMEOUT)
            .unwrap();
        assert!(finished.status.success(), "{}", finished.stderr);
        assert!(
            !finished.stdout.contains("test safeguard"),
            "{}",
            finished.stdout
        );
        home.remove().unwrap();
    }

    #[test]
    fn safeguard_refuses_the_default_folders() {
        let home = TestHome::new("safeguard_refuses_the_default_folders").unwrap();
        let mut command = GatewayCommand::new(&home);
        for name in [
            "USERPROFILE",
            "HOME",
            "TMP",
            "TEMP",
            "TMPDIR",
            "LOCALAPPDATA",
            "APPDATA",
            "HF_HOME",
            "HF_HUB_CACHE",
        ] {
            if let Some(value) = real(name) {
                command = command.env(name, value);
            }
        }
        let stderr = expect_refusal(&home, command);
        assert!(stderr.contains("the real ~/.runvil"), "{stderr}");
        assert!(
            stderr.contains(&real_home().display().to_string()),
            "{stderr}"
        );
        home.remove().unwrap();
    }

    #[test]
    fn safeguard_refuses_the_real_home_folder_on_its_own() {
        let home = TestHome::new("safeguard_refuses_the_real_home_folder_on_its_own").unwrap();
        let temp_hub = home.home().join("hf").join("hub");
        let command = GatewayCommand::new(&home)
            .env("USERPROFILE", real_home())
            .env("HOME", real_home())
            .env("HF_HUB_CACHE", &temp_hub);
        let stderr = expect_refusal(&home, command);
        assert!(stderr.contains("the home folder"), "{stderr}");
        assert!(stderr.contains("is in the real ~/.runvil"), "{stderr}");
        assert!(stderr.contains("the settings file"), "{stderr}");
        assert!(!stderr.contains("Hugging Face cache"), "{stderr}");
        home.remove().unwrap();
    }

    #[test]
    fn safeguard_refuses_the_real_hugging_face_hub_cache_on_its_own() {
        let home =
            TestHome::new("safeguard_refuses_the_real_hugging_face_hub_cache_on_its_own").unwrap();
        let hub = real_hf_hub();
        let stderr = expect_refusal(&home, GatewayCommand::new(&home).env("HF_HUB_CACHE", &hub));
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains("the Hugging Face cache"), "{stderr}");
        assert!(stderr.contains(&hub.display().to_string()), "{stderr}");
        home.remove().unwrap();
    }

    #[test]
    fn safeguard_refuses_the_real_hugging_face_home_on_its_own() {
        let home =
            TestHome::new("safeguard_refuses_the_real_hugging_face_home_on_its_own").unwrap();
        let hf_home = real_hf_home();
        let stderr = expect_refusal(&home, GatewayCommand::new(&home).env("HF_HOME", &hf_home));
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains(&hf_home.display().to_string()), "{stderr}");
        home.remove().unwrap();
    }

    #[test]
    fn safeguard_refuses_in_a_separately_started_executable() {
        // Started directly, with the test process's own environment, as a user
        // would start it: not through the harness at all.
        let mut child = Command::new(gateway_exe().unwrap())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + REFUSAL_DEADLINE;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("the separately started Gateway kept running");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut stderr = String::new();
        std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut stderr).unwrap();
        assert!(!status.success(), "{stderr}");
        assert!(stderr.starts_with("test safeguard: "), "{stderr}");
    }

    #[test]
    fn harness_refuses_to_start_a_gateway_with_a_real_folder() {
        let home = TestHome::new("harness_refuses_to_start_a_gateway_with_a_real_folder").unwrap();
        for (name, value) in [
            ("USERPROFILE", real_home()),
            ("HF_HUB_CACHE", real_hf_hub()),
            ("HF_HOME", real_hf_home()),
            ("TMP", std::env::temp_dir()),
            (
                "USERPROFILE",
                home.root().join("home").join("..").join("..").join("x"),
            ),
        ] {
            let error = GatewayCommand::new(&home)
                .env(name, &value)
                .run(REFUSAL_DEADLINE)
                .unwrap_err();
            assert!(
                matches!(error, HarnessError::Outside { .. }),
                "{name}={}: {error}",
                value.display()
            );
        }
        home.remove().unwrap();
    }

    #[test]
    fn harness_gives_each_test_its_own_folder_and_removes_it() {
        let name = "harness_gives_each_test_its_own_folder_and_removes_it";
        let first = TestHome::new(name).unwrap();
        let second = TestHome::new(name).unwrap();
        assert_ne!(first.root(), second.root());
        let pid = std::process::id().to_string();
        for home in [&first, &second] {
            let folder = home
                .root()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            assert!(folder.contains(name) && folder.contains(&pid), "{folder}");
            assert!(home.root().starts_with(std::env::temp_dir()));
        }
        let roots = [first.root().to_path_buf(), second.root().to_path_buf()];
        std::fs::write(first.home().join("file"), "x").unwrap();
        first.remove().unwrap();
        second.remove().unwrap();
        assert!(roots.iter().all(|root| !root.exists()));
    }

    #[test]
    fn harness_environment_clears_real_variables_and_stays_inside() {
        let home =
            TestHome::new("harness_environment_clears_real_variables_and_stays_inside").unwrap();
        let vars = GatewayCommand::new(&home).environment();
        for (key, _) in &vars {
            let key = key.to_string_lossy();
            assert!(
                !CLEARED.iter().any(|name| name.eq_ignore_ascii_case(&key)),
                "{key} is passed on"
            );
        }
        for place in gateway_places(&vars) {
            assert!(
                place.path.starts_with(home.root()),
                "{} {}",
                place.name,
                place.path.display()
            );
        }
        home.remove().unwrap();
    }
}
