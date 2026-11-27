//! Starting and watching the start-up profile's model servers (S-1.2,
//! S-1.7 to S-1.22) and the model list (S-9, C-5), checked from outside:
//! the built Gateway, the fake llama-server named by `RUNVIL_LLAMA_SERVER`
//! (installed in the test folder with its state folder), model files that
//! are GGUF files on this computer (no download), and the routes, log and
//! files the Gateway leaves.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;
    use std::net::{SocketAddr, TcpStream};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
    use gateway_conformance::http::request;
    use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
    use gateway_fakes::llama::{self, Control, RunRecord};
    use serde_json::Value;

    /// How long the background work may take.
    pub(super) const BACKGROUND: Duration = Duration::from_secs(60);

    /// A test's home, with the fake llama-server installed and its state
    /// folder.
    pub(super) struct Setup {
        pub(super) home: TestHome,
        pub(super) state: PathBuf,
        pub(super) program: PathBuf,
    }

    /// The model file of `name` in the test folder.
    pub(super) fn model_file(home: &TestHome, name: &str) -> PathBuf {
        let safe: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        home.root().join("gguf").join(format!("{safe}.gguf"))
    }

    /// The MVP's saved-conversations folder, `<home>/.runvil/
    /// runtime/llama-slots` (S-11.11; PLAN.md, the owner's sprint-2 answer).
    pub(super) fn slots_dir(home: &TestHome) -> PathBuf {
        home.home()
            .join(".runvil")
            .join("runtime")
            .join("llama-slots")
    }

    /// `path` as written in the settings file.
    pub(super) fn toml_path(path: &std::path::Path) -> String {
        path.display().to_string().replace('\\', "/")
    }

    /// A home whose profile loads `models` (name, more lines of its
    /// `[[local_model]]` entry) from GGUF files in the test folder, with
    /// `extra` added to the settings, and the fake llama-server told
    /// `control`.
    pub(super) fn setup(
        test_name: &str,
        control: &Control,
        models: &[(&str, &str)],
        extra: &str,
    ) -> Setup {
        let home = TestHome::new(test_name).unwrap();
        let bin = home.root().join("llama-bin");
        let state = home.root().join("llama-state");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&state).unwrap();
        let program =
            llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state).unwrap();
        llama::write_control(&state, control).unwrap();
        let mut text = format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"models-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n{extra}\n"
        );
        let mut names = Vec::new();
        for (name, lines) in models {
            let file = model_file(&home, name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"GGUF for the fake").unwrap();
            writeln!(
                text,
                "[[local_model]]\nname = \"{name}\"\nsource = \"{}\"\n{lines}",
                toml_path(&file)
            )
            .unwrap();
            names.push(format!("\"{name}\""));
        }
        writeln!(
            text,
            "[[profile]]\nname = \"default\"\nmodels = [{}]",
            names.join(", ")
        )
        .unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, text).unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        Setup {
            home,
            state,
            program,
        }
    }

    pub(super) fn launch(setup: &Setup) -> (RunningGateway, Discovery) {
        let command = GatewayCommand::new(&setup.home).env("RUNVIL_LLAMA_SERVER", &setup.program);
        start_live(&setup.home, command).unwrap()
    }

    pub(super) fn finish(setup: Setup, gateway: RunningGateway) {
        gateway.kill().unwrap();
        setup.home.remove().unwrap();
    }

    /// `GET path` with the key, as JSON.
    pub(super) fn get(found: &Discovery, path: &str) -> Value {
        request(found.port, "GET", path, &[&found.bearer()])
            .unwrap()
            .json()
            .unwrap()
    }

    pub(super) fn log(home: &TestHome) -> String {
        fs::read_to_string(log_path(home)).unwrap_or_default()
    }

    /// Asks `check` every 20 ms until it gives something, for up to
    /// [`BACKGROUND`].
    pub(super) fn wait_until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(found) = check() {
                return found;
            }
            assert!(started.elapsed() < BACKGROUND, "never: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits until the log holds `text`; the log then.
    pub(super) fn wait_for_log(home: &TestHome, text: &str) -> String {
        wait_until(&format!("{text:?} in the log"), || {
            let log = log(home);
            log.contains(text).then_some(log)
        })
    }

    /// The fake's serving starts, in order.
    pub(super) fn runs(setup: &Setup) -> Vec<RunRecord> {
        llama::runs(&setup.state)
            .unwrap_or_default()
            .into_iter()
            .filter(|run| run.start.is_some())
            .collect()
    }

    /// Waits until the fake has been started `n` times; those starts.
    pub(super) fn wait_for_runs(setup: &Setup, n: usize) -> Vec<RunRecord> {
        wait_until(&format!("{n} starts of the model server"), || {
            let runs = runs(setup);
            (runs.len() >= n).then_some(runs)
        })
    }

    /// Waits until `/v1/models` lists exactly `ids`; the list then.
    pub(super) fn wait_for_list(found: &Discovery, ids: &[&str]) -> Value {
        wait_until(&format!("/v1/models listing {ids:?}"), || {
            // One answer, both checked and returned.
            let list = get(found, "/v1/models");
            let now: Vec<&str> = list["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_str().unwrap())
                .collect();
            (now == ids).then_some(list.clone())
        })
    }

    /// Whether something listens on `port` of `127.0.0.1`.
    pub(super) fn listening(port: u16) -> bool {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
    }

    /// Waits up to `limit` until nothing listens on `port`.
    pub(super) fn wait_until_closed(port: u16, limit: Duration) {
        let started = Instant::now();
        while listening(port) {
            assert!(
                started.elapsed() < limit,
                "port {port} still open after {limit:?}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub(super) const NAME: &str = "qwen3:test";

    #[test]
    fn s1_2_s1_7_s1_8_s1_10_s1_12_s6_21_s9_1_s9_2_s10_23_s11_8_s11_11_c5_1_c5_2_c2_3_a_profile_model_starts_and_is_listed_once_ready()
     {
        let control = Control::every_start(llama::Start {
            load_until_released: true,
            ..llama::Start::default()
        });
        let setup = setup(
            "a_profile_model_starts",
            &control,
            &[(NAME, "context = 16384\n")],
            "",
        );
        let home = &setup.home;
        let (gateway, found) = launch(&setup);
        // While it starts: loading, busy, and not listed (S-10.23, S-9.1).
        let run = wait_for_runs(&setup, 1).remove(0);
        let status = wait_until("the model loading", || {
            let status = get(&found, "/admin/status");
            (status["loading_models"] == serde_json::json!([NAME])).then_some(status)
        });
        assert_eq!(
            status["progress"],
            serde_json::json!({"busy": true, "text": format!("Starting {NAME}")})
        );
        assert_eq!(status["models"], serde_json::json!([]));
        assert_eq!(
            get(&found, "/v1/models"),
            serde_json::json!({"object": "list", "data": []})
        );
        // Its command line (S-1.7, S-11.4) and port (S-1.8).
        let port = run.args.port.unwrap();
        let file = toml_path(&model_file(home, NAME));
        let port_text = port.to_string();
        // Then the build options its help shows (S-11.8, S-11.11, S-11.13).
        let slots = toml_path(&slots_dir(home));
        let expected = [
            "-m",
            &file,
            "--host",
            "127.0.0.1",
            "--port",
            &port_text,
            "--alias",
            NAME,
            "--jinja",
            "--no-webui",
            "-c",
            "16384",
            "--fit",
            "on",
            "--flash-attn",
            "on",
            "--metrics",
            "--no-context-shift",
            "--slot-save-path",
            &slots,
        ];
        let argv: Vec<String> = run
            .args
            .argv
            .iter()
            .map(|arg| arg.replace('\\', "/"))
            .collect();
        assert_eq!(argv, expected);
        // A fresh key, only in the environment, never the Gateway's own.
        let key = run.api_key.clone().unwrap();
        assert_eq!(key.len(), 64);
        assert!(
            key.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{key}"
        );
        assert_ne!(key, found.api_key);
        assert!(!run.args.argv.iter().any(|arg| arg.contains(&key)));
        // Ready: listed with the contract's fields, in order (S-9.2, C-5.1).
        llama::release_load(&setup.state).unwrap();
        let list = wait_for_list(&found, &[NAME]);
        let entry = &list["data"][0];
        let created = entry["created"].as_u64().unwrap();
        assert!(
            (found.epoch..=found.epoch + 5).contains(&created),
            "{entry}"
        );
        assert_eq!(
            *entry,
            serde_json::json!({
                "id": NAME, "object": "model", "created": created,
                "owned_by": "runvil-gateway", "kind": "chat", "description": "",
                "context": 16384, "thinking": "switchable", "images": false,
                "parallel_tool_calls": true,
            })
        );
        assert_fields_in_order(&found);
        let status = get(&found, "/admin/status");
        assert_eq!(status["models"], serde_json::json!([NAME]));
        assert_eq!(status["loading_models"], serde_json::json!([]));
        assert_eq!(
            status["progress"],
            serde_json::json!({"busy": false, "text": ""})
        );
        check_logs_and_requests(&setup, port, &key, &expected);
        finish(setup, gateway);
    }

    /// Checks the fields of the first entry of `/v1/models` come in S-9.2's order.
    fn assert_fields_in_order(found: &Discovery) {
        let raw = request(found.port, "GET", "/v1/models", &[&found.bearer()]).unwrap();
        let text = raw.text();
        let order = [
            "\"id\"",
            "\"object\":\"model\"",
            "\"created\"",
            "\"owned_by\"",
            "\"kind\"",
            "\"description\"",
            "\"context\"",
            "\"thinking\"",
            "\"images\"",
            "\"parallel_tool_calls\"",
        ];
        let places: Vec<usize> = order.iter().map(|key| text.find(key).unwrap()).collect();
        assert!(places.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
    }

    /// The checks of the Gateway's log, the model server's own log file and
    /// the requests the model server received, once `NAME` is ready on
    /// `port` with `key` and the command line `expected` (S-1.7, S-1.10,
    /// S-1.12, S-6.6).
    fn check_logs_and_requests(setup: &Setup, port: u16, key: &str, expected: &[&str]) {
        let home = &setup.home;
        let log = wait_for_log(
            home,
            &format!("llama-server is ready for model \"{NAME}\" on port {port}"),
        );
        let starting = format!("starting llama-server for model \"{NAME}\" on port {port}");
        assert!(log.contains(&starting), "{log}");
        assert!(!log.contains(" ERROR "), "{log}");
        // Its own log file (S-1.12; in <home>/.runvil/logs).
        let server_log = home
            .home()
            .join(".runvil")
            .join("logs")
            .join(format!("llama-qwen3_test-{port}.log"));
        let server_log = fs::read_to_string(server_log).unwrap();
        let first = server_log.lines().next().unwrap().replace('\\', "/");
        let program = toml_path(&setup.program);
        assert_eq!(first, format!("# {program} {}", expected.join(" ")));
        assert!(
            server_log.contains("fake-llama-server: start 0"),
            "{server_log}"
        );
        assert!(!server_log.contains(key));
        // Every request to it carried its key.
        let requests = llama::requests(&setup.state).unwrap();
        let bearer = format!("Bearer {key}");
        assert!(requests.iter().any(|request| request.path() == "/props"));
        for request in &requests {
            assert_eq!(request.header("authorization"), Some(bearer.as_str()));
        }
    }

    #[test]
    fn s6_21_s6_14_s11_4_thinking_and_context_come_from_the_entry_or_the_model_server() {
        let control = Control {
            starts: vec![
                llama::Start {
                    chat_template: llama::PLAIN_TEMPLATE.to_owned(),
                    context: 8192,
                    ..llama::Start::default()
                },
                llama::Start::default(),
            ],
            ..Control::default()
        };
        let setup = setup(
            "thinking_and_context",
            &control,
            &[
                ("plain", ""),
                ("told", "context = 2048\nthinking = \"always\"\n"),
            ],
            "",
        );
        let (gateway, found) = launch(&setup);
        let list = wait_for_list(&found, &["plain", "told"]);
        assert_eq!(list["data"][0]["context"], 8192);
        assert_eq!(list["data"][0]["thinking"], "never");
        assert_eq!(list["data"][1]["context"], 2048);
        assert_eq!(list["data"][1]["thinking"], "always");
        let runs = runs(&setup);
        assert!(!runs[0].args.argv.contains(&"-c".to_owned()));
        assert!(
            runs[1]
                .args
                .argv
                .windows(2)
                .any(|pair| pair == ["-c", "2048"])
        );
        finish(setup, gateway);
    }
}

#[cfg(test)]
#[path = "models/failures.rs"]
mod failures;

#[cfg(test)]
#[path = "models/real.rs"]
mod real;

#[cfg(test)]
#[path = "models/chat.rs"]
mod chat;

#[cfg(test)]
#[path = "models/chat_errors.rs"]
mod chat_errors;

#[cfg(test)]
#[path = "models/early.rs"]
mod early;

#[cfg(test)]
#[path = "models/options.rs"]
mod options;

#[cfg(test)]
#[path = "models/harness_client.rs"]
mod harness_client;

#[cfg(test)]
#[path = "models/harness_errors.rs"]
mod harness_errors;

#[cfg(test)]
#[path = "models/loads.rs"]
mod loads;

#[cfg(test)]
#[path = "models/workshop.rs"]
mod workshop;

#[cfg(test)]
#[path = "models/limits.rs"]
mod limits;

#[cfg(test)]
#[path = "models/thinking.rs"]
mod thinking;

#[cfg(test)]
#[path = "models/profiles.rs"]
mod profiles;

#[cfg(test)]
#[path = "models/keyless.rs"]
mod keyless;

#[cfg(test)]
#[path = "models/record.rs"]
mod record;

#[cfg(test)]
#[path = "models/restarts.rs"]
mod restarts;

#[cfg(test)]
#[path = "models/old_list.rs"]
mod old_list;

#[cfg(test)]
#[path = "models/old_load.rs"]
mod old_load;

#[cfg(test)]
#[path = "models/old_template.rs"]
mod old_template;

#[cfg(test)]
#[path = "models/applied.rs"]
mod applied;

#[cfg(test)]
#[path = "models/list_names.rs"]
mod list_names;

#[cfg(test)]
#[path = "models/aliases.rs"]
mod aliases;

#[cfg(test)]
#[path = "models/forgiving.rs"]
mod forgiving;
