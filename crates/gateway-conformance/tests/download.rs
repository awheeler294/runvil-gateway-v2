//! Downloading the start-up profile's Hugging Face model (S-1.2, S-17,
//! S-18), checked from outside: the built Gateway, the fake Hugging Face
//! named by `[hf] base_url`, the fake llama-server named by
//! `RUNVIL_LLAMA_SERVER` (so a model server program is found), and the
//! files, log and routes the Gateway leaves.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{
        Discovery, LOCK_RELEASE_TIMEOUT, lock_file_within, log_path, run_dir, settings_path,
        start_live,
    };
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::hf::{self, FileOptions, HfConfig};
    use gateway_fakes::record::{self, RequestRecord};
    use gateway_fakes::rule::Rule;
    use gateway_fakes::{FakeServer, sha256_hex};
    use serde_json::Value;

    pub(super) const MODEL: &str = "Qwen/Qwen3-4B-GGUF:Q4_K_M";
    pub(super) const REPO: &str = "Qwen/Qwen3-4B-GGUF";
    pub(super) const FILE: &str = "Qwen3-4B-Q4_K_M.gguf";
    /// How long the background work may take.
    pub(super) const BACKGROUND: Duration = Duration::from_secs(90);

    /// A test's home, the fake Hugging Face and the model file's bytes.
    /// Fields are dropped in order: the fake stops before the home is
    /// removed, also when a test fails.
    pub(super) struct Setup {
        pub(super) hf: FakeServer,
        pub(super) bytes: Vec<u8>,
        pub(super) home: TestHome,
    }

    /// Bytes that differ from place to place, so a resume from the wrong
    /// place would show.
    pub(super) fn model_bytes(len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| u8::try_from((i * 31 + i / 251) % 251).unwrap())
            .collect()
    }

    pub(super) fn hf_root(home: &TestHome) -> PathBuf {
        home.root().join("hf")
    }

    /// A home whose settings load [`MODEL`] from the fake Hugging Face,
    /// which serves `QWEN`'s repo with the model file (`len` bytes), another
    /// quant and a README, configured by `config`. `extra_hf` is added to
    /// the `[hf]` section.
    pub(super) fn setup(test: &str, len: usize, config: &HfConfig, extra_hf: &str) -> Setup {
        let home = TestHome::new(test).unwrap();
        let root = hf_root(&home);
        let bytes = model_bytes(len);
        hf::add_file(&root, REPO, FILE, &bytes).unwrap();
        hf::add_file(&root, REPO, "Qwen3-4B-Q8_0.gguf", b"another quant").unwrap();
        hf::add_file(&root, REPO, "README.md", b"# Qwen3-4B").unwrap();
        hf::write_config(&root, config).unwrap();
        let hf = FakeServer::start(&fake_exe("fake-hf").unwrap(), &root).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"download-test-key\"\n\n\
                 [hf]\nbase_url = \"{}\"\n{extra_hf}\n\
                 [[local_model]]\nname = \"{MODEL}\"\nsource = \"{MODEL}\"\ncontext = 16384\n\n\
                 [[profile]]\nname = \"default\"\nmodels = [\"{MODEL}\"]\n",
                hf.url()
            ),
        )
        .unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        Setup { hf, bytes, home }
    }

    /// The command for a Gateway that finds the fake llama-server, installed
    /// once in the test folder with its state folder, so it starts the
    /// downloaded model (milestone 2.3).
    pub(super) fn command(home: &TestHome) -> GatewayCommand<'_> {
        let bin = home.root().join("llama-bin");
        let program = bin.join(gateway_fakes::llama::program_name());
        if !program.exists() {
            let state = home.root().join("llama-state");
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(&state).unwrap();
            gateway_fakes::llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state)
                .unwrap();
        }
        GatewayCommand::new(home).env("RUNVIL_LLAMA_SERVER", program)
    }

    pub(super) fn launch(home: &TestHome) -> (RunningGateway, Discovery) {
        start_live(home, command(home)).unwrap()
    }

    pub(super) fn log(home: &TestHome) -> String {
        fs::read_to_string(log_path(home)).unwrap_or_default()
    }

    /// Waits until the log holds `text`; the log then.
    pub(super) fn wait_for_log(home: &TestHome, text: &str) -> String {
        let started = Instant::now();
        loop {
            let log = log(home);
            if log.contains(text) {
                return log;
            }
            assert!(
                started.elapsed() < BACKGROUND,
                "no {text:?} in the log:\n{log}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The log line that ends a model's files being made sure of.
    pub(super) fn ready_line(home: &TestHome) -> String {
        format!(
            "model \"{MODEL}\": its file is ready at {}",
            target(home).display()
        )
    }

    /// Where the model file goes (S-18.1, PLAN.md decision 1).
    pub(super) fn target(home: &TestHome) -> PathBuf {
        repo_dir(home).join(FILE)
    }

    pub(super) fn repo_dir(home: &TestHome) -> PathBuf {
        home.home()
            .join(".runvil")
            .join("models")
            .join("Qwen")
            .join("Qwen3-4B-GGUF")
    }

    pub(super) fn part(home: &TestHome) -> PathBuf {
        repo_dir(home).join(format!("{FILE}.part"))
    }

    /// The fake Hugging Face's requests whose path ends with `end`.
    pub(super) fn requests_ending(home: &TestHome, end: &str) -> Vec<RequestRecord> {
        record::requests(&hf_root(home))
            .unwrap()
            .into_iter()
            .filter(|request| request.path().ends_with(end))
            .collect()
    }

    /// Stops `gateway` and starts another in `home` with a fresh log, once
    /// the first one's instance lock is free.
    pub(super) fn restart(home: &TestHome, gateway: RunningGateway) -> (RunningGateway, Discovery) {
        stop_for_restart(home, gateway);
        launch(home)
    }

    /// Stops `gateway`, waits until its instance lock is free and removes
    /// its log, so the next Gateway in `home` starts a fresh one.
    pub(super) fn stop_for_restart(home: &TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        let lock = run_dir(home).join("gateway.instance.lock");
        drop(
            lock_file_within(&lock, LOCK_RELEASE_TIMEOUT)
                .unwrap()
                .unwrap(),
        );
        fs::remove_file(log_path(home)).unwrap();
    }

    pub(super) fn finish(setup: Setup, gateway: RunningGateway) {
        gateway.kill().unwrap();
        setup.hf.stop().unwrap();
        setup.home.remove().unwrap();
    }

    pub(super) fn assert_downloaded(home: &TestHome, bytes: &[u8]) {
        assert_eq!(fs::read(target(home)).unwrap(), bytes);
        assert!(!part(home).exists());
    }

    #[test]
    fn s1_2_s17_3_s18_1_s18_3_s18_5_s18_6_downloads_the_profile_model_once_and_not_after_a_restart()
    {
        let config = HfConfig {
            page_size: Some(1),
            redirect_downloads: true,
            ..HfConfig::default()
        };
        let setup = setup(
            "s18_1_downloads_the_profile_model_once",
            300_000,
            &config,
            "",
        );
        let home = &setup.home;
        let (gateway, _) = launch(home);
        let log = wait_for_log(home, &ready_line(home));
        assert!(!log.contains(" ERROR "), "{log}");
        assert_downloaded(home, &setup.bytes);
        // The file list: recursive, page after page (S-17.3).
        let lists = requests_ending(home, "/api/models/Qwen/Qwen3-4B-GGUF/tree/main");
        assert!(lists.len() >= 3, "{lists:?}");
        assert!(
            lists
                .iter()
                .all(|list| list.target.contains("recursive=true"))
        );
        // Only the chosen quant is fetched, by its resolve address, then
        // from the file host it redirects to (S-18.3, S-17.4).
        assert_eq!(requests_ending(home, "Qwen3-4B-Q8_0.gguf").len(), 0);
        let fetched = requests_ending(home, &format!("/{FILE}"));
        assert_eq!(fetched.len(), 2, "{fetched:?}");
        assert_eq!(fetched[0].path(), format!("/{REPO}/resolve/main/{FILE}"));
        assert_eq!(fetched[1].path(), format!("/files/{REPO}/{FILE}"));
        let agent = format!("runvil-gateway/{}", env!("CARGO_PKG_VERSION"));
        for request in record::requests(&hf_root(home)).unwrap() {
            assert_eq!(request.header("user-agent"), Some(agent.as_str()));
        }
        // The download record (S-18.6).
        let text = fs::read_to_string(repo_dir(home).join(".runvil-Q4_K_M.json")).unwrap();
        let record: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            record,
            serde_json::json!({
                "model": [{"path": FILE, "size": 300_000, "sha256": sha256_hex(&setup.bytes)}],
                "mmproj": null,
                "helpers": [],
            })
        );
        assert!(text.contains("\n  \"model\": ["), "{text}");
        // A restart lists the repo again but downloads nothing.
        let (gateway, _) = restart(home, gateway);
        wait_for_log(home, &ready_line(home));
        assert!(requests_ending(home, "/tree/main").len() > lists.len());
        assert_eq!(requests_ending(home, &format!("/{FILE}")).len(), 2);
        assert_downloaded(home, &setup.bytes);
        finish(setup, gateway);
    }

    #[test]
    fn s18_4_a_dropped_connection_resumes_with_a_range() {
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/{FILE}"),
            FileOptions {
                drop_after: Some(70_000),
                drop_times: Some(1),
                ..FileOptions::default()
            },
        );
        let setup = setup("s18_4_a_dropped_connection_resumes", 200_000, &config, "");
        let home = &setup.home;
        let (gateway, _) = launch(home);
        wait_for_log(home, &ready_line(home));
        assert_downloaded(home, &setup.bytes);
        let fetched = requests_ending(home, &format!("/{FILE}"));
        assert_eq!(fetched.len(), 2, "{fetched:?}");
        assert_eq!(fetched[0].header("range"), None);
        assert_eq!(fetched[1].header("range"), Some("bytes=70000-"));
        finish(setup, gateway);
    }

    #[test]
    fn s18_4_a_part_file_left_by_an_earlier_run_is_resumed_and_an_ignored_range_starts_over() {
        let setup = setup(
            "s18_4_a_part_file_is_resumed",
            100_000,
            &HfConfig::default(),
            "",
        );
        let home = &setup.home;
        fs::create_dir_all(repo_dir(home)).unwrap();
        fs::write(part(home), &setup.bytes[..40_000]).unwrap();
        let (gateway, _) = launch(home);
        wait_for_log(home, &ready_line(home));
        assert_downloaded(home, &setup.bytes);
        let fetched = requests_ending(home, &format!("/{FILE}"));
        assert_eq!(fetched.len(), 1);
        assert_eq!(fetched[0].header("range"), Some("bytes=40000-"));
        let lock = run_dir(home).join("gateway.instance.lock");
        gateway.kill().unwrap();
        drop(
            lock_file_within(&lock, LOCK_RELEASE_TIMEOUT)
                .unwrap()
                .unwrap(),
        );
        fs::remove_file(log_path(home)).unwrap();
        // A range the server ignores (200): the `.part` file is emptied.
        fs::remove_file(target(home)).unwrap();
        fs::write(part(home), &setup.bytes[..10_000]).unwrap();
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/{FILE}"),
            FileOptions {
                ignore_range: true,
                ..FileOptions::default()
            },
        );
        hf::write_config(&hf_root(home), &config).unwrap();
        let (gateway, _) = launch(home);
        wait_for_log(home, &ready_line(home));
        assert_eq!(requests_ending(home, &format!("/{FILE}")).len(), 2);
        assert_downloaded(home, &setup.bytes);
        finish(setup, gateway);
    }

    #[test]
    fn s18_4_gives_up_after_four_tries() {
        let config = HfConfig {
            rules: vec![Rule::new(&format!("/{REPO}/resolve/"), 503, "busy")],
            ..HfConfig::default()
        };
        let setup = setup("s18_4_gives_up_after_four_tries", 1000, &config, "");
        let home = &setup.home;
        let (gateway, _) = launch(home);
        wait_for_log(
            home,
            &format!(
                "model \"{MODEL}\": downloading {FILE} gave up after 4 tries: Hugging Face answered 503 for {REPO}"
            ),
        );
        assert_eq!(requests_ending(home, &format!("/{FILE}")).len(), 4);
        assert!(!target(home).exists());
        finish(setup, gateway);
    }

    #[test]
    fn s18_5_a_file_that_fails_its_checksum_is_discarded() {
        let listed = "ab".repeat(32);
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/{FILE}"),
            FileOptions {
                sha256: Some(listed.clone()),
                ..FileOptions::default()
            },
        );
        let setup = setup("s18_5_a_file_that_fails_its_checksum", 5000, &config, "");
        let home = &setup.home;
        let (gateway, _) = launch(home);
        let found = sha256_hex(&setup.bytes);
        wait_for_log(
            home,
            &format!(
                "model \"{MODEL}\": {FILE} failed its checksum (expected sha256 {listed}, got {found}); the download was discarded"
            ),
        );
        assert!(!target(home).exists());
        assert!(!part(home).exists());
        // Not retried.
        assert_eq!(requests_ending(home, &format!("/{FILE}")).len(), 1);
        // A file listed with no checksum is checked by its length only.
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/{FILE}"),
            FileOptions {
                no_lfs: true,
                ..FileOptions::default()
            },
        );
        hf::write_config(&hf_root(home), &config).unwrap();
        let (gateway, _) = restart(home, gateway);
        wait_for_log(home, &ready_line(home));
        assert_downloaded(home, &setup.bytes);
        let text = fs::read_to_string(repo_dir(home).join(".runvil-Q4_K_M.json")).unwrap();
        let record: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(record["model"][0]["sha256"], Value::Null);
        finish(setup, gateway);
    }

    #[test]
    fn s17_3_s17_16_a_repo_that_is_missing_or_lacks_the_quant_fails_with_its_reason() {
        let setup = setup("s17_3_a_missing_repo_fails", 10, &HfConfig::default(), "");
        let home = &setup.home;
        fs::remove_dir_all(hf_root(home).join("repos")).unwrap();
        let (gateway, _) = launch(home);
        wait_for_log(
            home,
            &format!(
                "model \"{MODEL}\": Hugging Face refused access to {REPO} (401). If it is gated or private, accept its license on huggingface.co and save a Hugging Face token in Settings or set HF_TOKEN."
            ),
        );
        let config = HfConfig {
            missing_repo_404: true,
            ..HfConfig::default()
        };
        hf::write_config(&hf_root(home), &config).unwrap();
        let (gateway, _) = restart(home, gateway);
        wait_for_log(
            home,
            &format!("model \"{MODEL}\": {REPO} was not found on Hugging Face (404)"),
        );
        hf::add_file(&hf_root(home), REPO, "Qwen3-4B-Q8_0.gguf", b"x").unwrap();
        let (gateway, _) = restart(home, gateway);
        wait_for_log(
            home,
            &format!(
                "model \"{MODEL}\": no GGUF file for quant \"Q4_K_M\". Files in the repo: Qwen3-4B-Q8_0.gguf"
            ),
        );
        finish(setup, gateway);
    }

    #[test]
    fn s1_4_without_a_model_server_program_nothing_is_downloaded() {
        let setup = setup(
            "s1_4_without_a_program_nothing_is_downloaded",
            10,
            &HfConfig::default(),
            "",
        );
        let home = &setup.home;
        // GitHub cannot be reached, so the automatic install fails.
        let (gateway, _) = start_live(home, GatewayCommand::new(home)).unwrap();
        // The automatic install failed: its reason (S-13.41).
        wait_for_log(
            home,
            &format!(
                "model \"{MODEL}\": llama.cpp could not be installed automatically (cannot reach GitHub"
            ),
        );
        assert!(record::requests(&hf_root(home)).unwrap().is_empty());
        finish(setup, gateway);
    }
}

#[cfg(test)]
#[path = "download/more.rs"]
mod more;

#[cfg(test)]
#[path = "download/harness.rs"]
mod harness;

#[cfg(test)]
#[path = "download/resume.rs"]
mod resume;

#[cfg(test)]
#[path = "download/chat.rs"]
mod chat;

#[cfg(test)]
#[path = "download/bind_first.rs"]
mod bind_first;

#[cfg(test)]
#[path = "download/first_run.rs"]
mod first_run;

#[cfg(test)]
#[path = "download/load.rs"]
mod load;

#[cfg(test)]
#[path = "download/link.rs"]
mod link;

#[cfg(test)]
#[path = "download/hf_token.rs"]
mod hf_token;

// Milestone 14.10: a token Hugging Face refuses (S-17.6, S-17.7, S-18.14).
#[cfg(test)]
#[path = "download/hf_refused.rs"]
mod hf_refused;

// Milestone 14.11: the load route's own token header (S-10.30, S-18.13).
#[cfg(test)]
#[path = "download/load_token.rs"]
mod load_token;
