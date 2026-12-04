//! The download manager, checked from outside (S-18.15 to S-18.21,
//! S-18.29, S-1.25, C-8.5): `POST`, `GET` and `DELETE /admin/downloads`
//! against the fake Hugging Face named by `[hf] base_url`, and the files,
//! records and marks the built Gateway leaves in its models folder. More in
//! `downloads/cancel.rs`, `downloads/refusals.rs` and `downloads/loads.rs`.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{Discovery, settings_path, start_live};
    use gateway_conformance::http::{RawResponse, post, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::hf::{self, HfConfig};
    use gateway_fakes::record::{self, RequestRecord};
    use gateway_fakes::{FakeServer, sha256_hex};
    use serde_json::{Value, json};

    pub(super) const REPO: &str = "Qwen/Qwen3-4B-GGUF";
    pub(super) const MODEL: &str = "Qwen/Qwen3-4B-GGUF:Q4_K_M";
    pub(super) const FILE: &str = "Qwen3-4B-Q4_K_M.gguf";
    pub(super) const PROJECTOR: &str = "mmproj-Qwen3-4B-f16.gguf";
    /// A repo without a projector.
    pub(super) const PLAIN: &str = "acme/Plain-GGUF";
    pub(super) const OWNER_TOKEN: &str = "hf_owner_download_token";
    /// How long a job may take.
    const WAIT: Duration = Duration::from_secs(60);

    /// A test's home and the fake Hugging Face. Fields are dropped in
    /// order: the fake stops before the home is removed, also when a test
    /// fails.
    pub(super) struct Setup {
        pub(super) hf: FakeServer,
        pub(super) gateway: RunningGateway,
        pub(super) found: Discovery,
        pub(super) bytes: Vec<u8>,
        pub(super) home: TestHome,
    }

    /// Bytes that differ from place to place, so a resume from the wrong
    /// place would show.
    fn model_bytes(len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| u8::try_from((i * 31 + i / 251) % 251).unwrap())
            .collect()
    }

    pub(super) fn hf_root(home: &TestHome) -> PathBuf {
        home.root().join("hf")
    }

    /// A Gateway whose `[hf]` names the fake Hugging Face and the owner's
    /// token, which serves [`REPO`] (the model file of `len` bytes, another
    /// quant, a projector and a README) and [`PLAIN`], configured by
    /// `config`; `extra` is added to the settings file, and the Gateway
    /// finds the fake llama-server.
    pub(super) fn setup(test: &str, len: usize, config: &HfConfig, extra: &str) -> Setup {
        let home = TestHome::new(test).unwrap();
        let root = hf_root(&home);
        let bytes = model_bytes(len);
        hf::add_file(&root, REPO, FILE, &bytes).unwrap();
        hf::add_file(&root, REPO, "Qwen3-4B-Q8_0.gguf", &[2; 800]).unwrap();
        hf::add_file(&root, REPO, PROJECTOR, &[3; 50]).unwrap();
        hf::add_file(&root, REPO, "README.md", b"# Qwen3-4B").unwrap();
        hf::add_file(&root, PLAIN, "Plain-Q4_K_M.gguf", &[4; 30]).unwrap();
        hf::write_config(&root, config).unwrap();
        let hf = FakeServer::start(&fake_exe("fake-hf").unwrap(), &root).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            format!(
                "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"downloads-test-key\"\n\n\
                 [hf]\nbase_url = \"{}\"\ntoken = \"{OWNER_TOKEN}\"\n\n{extra}\n\
                 [[profile]]\nname = \"default\"\nmodels = []\n",
                hf.url()
            ),
        )
        .unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        let bin = home.root().join("llama-bin");
        let state = home.root().join("llama-state");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&state).unwrap();
        let program =
            gateway_fakes::llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state)
                .unwrap();
        let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", program);
        let (gateway, found) = start_live(&home, command).unwrap();
        Setup {
            hf,
            gateway,
            found,
            bytes,
            home,
        }
    }

    pub(super) fn finish(setup: Setup) {
        let Setup {
            hf, gateway, home, ..
        } = setup;
        gateway.kill().unwrap();
        hf.stop().unwrap();
        home.remove().unwrap();
    }

    pub(super) fn models_dir(home: &TestHome) -> PathBuf {
        home.home().join(".runvil").join("models")
    }

    /// `repo`'s folder in the models folder.
    pub(super) fn repo_dir(home: &TestHome, repo: &str) -> PathBuf {
        repo.split('/')
            .fold(models_dir(home), |folder, part| folder.join(part))
    }

    /// The sign-in cookie `/auth` sets, with the page's own
    /// `Sec-Fetch-Site`.
    pub(super) fn page(found: &Discovery) -> [String; 2] {
        let path = format!("/auth?key={}", found.api_key);
        let answer = request(found.port, "GET", &path, &[]).unwrap();
        assert_eq!(answer.status, 302);
        let set = answer.header("set-cookie").unwrap();
        [
            format!("Cookie: {}", set.split(';').next().unwrap()),
            "Sec-Fetch-Site: same-origin".to_owned(),
        ]
    }

    /// `POST /admin/downloads` with `headers` and `body`.
    pub(super) fn start(found: &Discovery, headers: &[&str], body: &Value) -> RawResponse {
        post(found.port, "/admin/downloads", headers, &body.to_string()).unwrap()
    }

    /// `GET /admin/downloads`'s rows, with the key.
    pub(super) fn rows(found: &Discovery) -> Vec<Value> {
        let answer = request(found.port, "GET", "/admin/downloads", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json().unwrap()["downloads"]
            .as_array()
            .unwrap()
            .clone()
    }

    /// Job `id`'s row, when listed.
    pub(super) fn row(found: &Discovery, id: u64) -> Option<Value> {
        rows(found).into_iter().find(|row| row["id"] == json!(id))
    }

    /// Waits until job `id`'s row satisfies `done`; the row then.
    pub(super) fn wait_for(found: &Discovery, id: u64, done: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let row = row(found, id).unwrap();
            if done(&row) {
                return row;
            }
            assert!(started.elapsed() < WAIT, "job {id} never got there: {row}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Waits until job `id` has ended; its row then.
    pub(super) fn wait_ended(found: &Discovery, id: u64) -> Value {
        wait_for(found, id, |row| row["status"] != json!("running"))
    }

    /// An error answer's status, code and message.
    pub(super) fn refusal(answer: &RawResponse) -> (u16, String, String) {
        let body = answer.json().unwrap();
        assert!(
            body["error"].is_object(),
            "not an error answer: {} {}",
            answer.status,
            answer.text()
        );
        (
            answer.status,
            body["error"]["code"].as_str().unwrap().to_owned(),
            body["error"]["message"].as_str().unwrap().to_owned(),
        )
    }

    /// The fake Hugging Face's requests whose path ends with `end`.
    pub(super) fn requests_ending(home: &TestHome, end: &str) -> Vec<RequestRecord> {
        record::requests(&hf_root(home))
            .unwrap()
            .into_iter()
            .filter(|request| request.path().ends_with(end))
            .collect()
    }

    /// The names in `folder`, sorted; empty when it is missing.
    pub(super) fn names(folder: &std::path::Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// `GET /admin/library`'s row named `name`, with the key.
    pub(super) fn library_row(found: &Discovery, name: &str) -> Option<Value> {
        let answer = request(found.port, "GET", "/admin/library", &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        let rows = answer.json().unwrap()["models"].as_array().unwrap().clone();
        rows.into_iter().find(|row| row["name"] == json!(name))
    }

    #[test]
    fn c8_5_s18_15_s18_16_s18_18_s18_19_s18_6_a_download_with_its_projector_becomes_a_local_model()
    {
        let setup = setup(
            "s18_15_a_download_becomes_a_model",
            120_000,
            &HfConfig::default(),
            "",
        );
        let (found, home) = (&setup.found, &setup.home);
        let key = found.bearer();
        assert!(rows(found).is_empty());
        let answer = start(found, &[&key], &json!({"source": MODEL}));
        assert_eq!(answer.status, 202, "{}", answer.text());
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let started = answer.json().unwrap();
        assert_eq!(started["id"], 1);
        assert_eq!(started["source"], MODEL);
        assert_eq!(started["started_by"], "download");
        assert_eq!(started["model"], Value::Null);
        assert_eq!(started["error"], Value::Null);
        let keys: Vec<&String> = started.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 11, "{started}");
        let done = wait_ended(found, 1);
        let total = 120_000 + 50;
        assert_eq!(
            done,
            json!({
                "id": 1, "source": MODEL, "status": "done", "error": null,
                "bytes_done": total, "bytes_total": total, "fraction": 1.0,
                "bytes_per_second": 0, "eta_seconds": null, "model": MODEL,
                "started_by": "download",
            })
        );
        // The files, and the record naming the projector (S-18.6).
        let folder = repo_dir(home, REPO);
        assert_eq!(fs::read(folder.join(FILE)).unwrap(), setup.bytes);
        assert_eq!(fs::read(folder.join(PROJECTOR)).unwrap(), [3; 50]);
        assert_eq!(names(&folder), [".runvil-Q4_K_M.json", FILE, PROJECTOR]);
        let record: Value =
            serde_json::from_slice(&fs::read(folder.join(".runvil-Q4_K_M.json")).unwrap()).unwrap();
        assert_eq!(
            record,
            json!({
                "model": [{"path": FILE, "size": 120_000, "sha256": sha256_hex(&setup.bytes)}],
                "mmproj": {"path": PROJECTOR, "size": 50, "sha256": sha256_hex(&[3; 50])},
                "helpers": [],
            })
        );
        // Only the version's files were fetched, model file first.
        let fetched: Vec<String> = requests_ending(home, ".gguf")
            .iter()
            .map(|request| request.path().to_owned())
            .collect();
        assert_eq!(
            fetched,
            [
                format!("/{REPO}/resolve/main/{FILE}"),
                format!("/{REPO}/resolve/main/{PROJECTOR}")
            ]
        );
        // A model on the Local list, with vision (S-18.18, S-9.16).
        let listed = library_row(found, MODEL).unwrap();
        assert_eq!(listed["downloaded"], true);
        assert_eq!(listed["size_bytes"], total);
        let info = request(
            found.port,
            "GET",
            "/admin/model-info?model=Qwen%2FQwen3-4B-GGUF%3AQ4_K_M",
            &[&key],
        )
        .unwrap();
        assert_eq!(info.json().unwrap()["vision"], true, "{}", info.text());
        // Again: a new job, which finds every file there and fetches none.
        let answer = start(found, &[&key], &json!({"source": MODEL}));
        assert_eq!(answer.status, 202);
        assert_eq!(answer.json().unwrap()["id"], 2);
        let again = wait_ended(found, 2);
        assert_eq!(
            (again["status"].clone(), again["bytes_done"].clone()),
            (json!("done"), json!(total))
        );
        assert_eq!(requests_ending(home, ".gguf").len(), 2);
        assert_eq!(rows(found).len(), 2);
        finish(setup);
    }

    #[test]
    fn s18_19_s18_3_two_versions_downloading_at_once_fetch_their_projector_once() {
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/{PROJECTOR}"),
            hf::FileOptions {
                bytes_per_second: Some(25),
                ..hf::FileOptions::default()
            },
        );
        let setup = setup("s18_19_one_projector_for_two", 1_000, &config, "");
        let (found, home) = (&setup.found, &setup.home);
        let key = found.bearer();
        for source in [MODEL, "Qwen/Qwen3-4B-GGUF:Q8_0"] {
            let answer = start(found, &[&key], &json!({"source": source}));
            assert_eq!(answer.status, 202, "{}", answer.text());
        }
        for id in [1, 2] {
            assert_eq!(wait_ended(found, id)["status"], "done");
        }
        assert_eq!(requests_ending(home, PROJECTOR).len(), 1);
        let folder = repo_dir(home, REPO);
        assert_eq!(fs::read(folder.join(PROJECTOR)).unwrap(), [3; 50]);
        for quant in ["Q4_K_M", "Q8_0"] {
            let record: Value = serde_json::from_slice(
                &fs::read(folder.join(format!(".runvil-{quant}.json"))).unwrap(),
            )
            .unwrap();
            assert_eq!(record["mmproj"]["path"], PROJECTOR, "{quant}");
            assert!(library_row(found, &format!("{REPO}:{quant}")).is_some());
        }
        finish(setup);
    }

    #[test]
    fn s19_2_a_finished_download_appears_without_restart() {
        let setup = setup(
            "s19_2_a_finished_download_appears_without_restart",
            300,
            &HfConfig::default(),
            "",
        );
        let found = &setup.found;
        assert!(library_row(found, MODEL).is_none());
        let answer = start(found, &[&found.bearer()], &json!({"source": MODEL}));
        assert_eq!(answer.status, 202, "{}", answer.text());
        assert_eq!(wait_ended(found, 1)["status"], "done");
        // Nothing seen from outside shows the found models without a library
        // call, which updates first (`/v1/models` lists them with feature 10),
        // so this cannot tell the update at the job's end from the call's own;
        // the inside test `s19_2_a_finished_download_brings_the_library_up_to_date` does.
        let row = library_row(found, MODEL).unwrap();
        assert_eq!(row["added_by"], "download");
        assert_eq!(row["downloaded"], true);
        assert_eq!(row["size_bytes"], 300 + 50);
        finish(setup);
    }
}

#[cfg(test)]
#[path = "downloads/cancel.rs"]
mod cancel;

#[cfg(test)]
#[path = "downloads/refusals.rs"]
mod refusals;

#[cfg(test)]
#[path = "downloads/loads.rs"]
mod loads;

#[cfg(test)]
#[path = "downloads/remove.rs"]
mod remove;

#[cfg(test)]
#[path = "downloads/queue.rs"]
mod queue;
