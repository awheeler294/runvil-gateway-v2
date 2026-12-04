//! The Gateway and fake llama-server each test of `serving` starts, and
//! the helpers that read their answers.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::{RawResponse, post, request, send_post};
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome, fake_exe};
use gateway_fakes::llama::{self, Control};
use gateway_fakes::record::RequestRecord;
use serde_json::Value;

/// How long the background work may take.
const BACKGROUND: Duration = Duration::from_secs(60);

/// A test's Gateway and fake llama-server.
pub(super) struct Setup {
    gateway: Option<RunningGateway>,
    /// The fake Hugging Face of a test that downloads (`hosted`).
    hf: Option<gateway_fakes::FakeServer>,
    pub(super) found: Discovery,
    home: Option<TestHome>,
    state: PathBuf,
}

impl Setup {
    /// A Gateway whose profile loads `models` (names), each from a GGUF
    /// file in the test folder, with `extra` settings; the fake told
    /// `control`. Returns once `/v1/models` lists them all.
    pub(super) fn new(test_name: &str, control: &Control, models: &[&str], extra: &str) -> Self {
        Self::prepared(test_name, control, models, extra, |_| {})
    }

    /// [`Self::new`], with `prepare` run on the test home before the
    /// Gateway starts.
    pub(super) fn prepared(
        test_name: &str,
        control: &Control,
        models: &[&str],
        extra: &str,
        prepare: impl FnOnce(&TestHome),
    ) -> Self {
        Self::hosted(test_name, control, models, extra, |home| {
            prepare(home);
            (NO_HF.to_owned(), None)
        })
    }

    /// [`Self::new`], with the Hugging Face address and fake that
    /// `hugging_face` makes on the test home before the Gateway starts.
    pub(super) fn hosted(
        test_name: &str,
        control: &Control,
        models: &[&str],
        extra: &str,
        hugging_face: impl FnOnce(&TestHome) -> (String, Option<gateway_fakes::FakeServer>),
    ) -> Self {
        let home = TestHome::new(test_name).unwrap();
        let (hf_url, hf) = hugging_face(&home);
        let bin = home.root().join("llama-bin");
        let state = home.root().join("llama-state");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&state).unwrap();
        let program =
            llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state).unwrap();
        llama::write_control(&state, control).unwrap();
        let mut text = format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"serving-test-key\"\n\n\
             [hf]\nbase_url = \"{hf_url}\"\n\n{extra}\n"
        );
        for name in models {
            let file = home.root().join("gguf").join(format!("{name}.gguf"));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"GGUF for the fake").unwrap();
            let source = file.display().to_string().replace('\\', "/");
            // A name ending `-rerank` is a classifier (S-9.2, S-15.44).
            let kind = if name.ends_with("-rerank") {
                "kind = \"classifier\"\n"
            } else {
                ""
            };
            writeln!(
                text,
                "[[local_model]]\nname = \"{name}\"\nsource = \"{source}\"\n{kind}"
            )
            .unwrap();
        }
        let quoted: Vec<String> = models.iter().map(|name| format!("\"{name}\"")).collect();
        writeln!(
            text,
            "[[profile]]\nname = \"default\"\nmodels = [{}]",
            quoted.join(", ")
        )
        .unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, text).unwrap();
        gateway_conformance::select_profile(&settings, "default").unwrap();
        let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", &program);
        let (gateway, found) = start_live(&home, command).unwrap();
        let setup = Self {
            gateway: Some(gateway),
            hf,
            found,
            home: Some(home),
            state,
        };
        setup.wait_for_list(models);
        setup
    }

    /// Waits until `/v1/models` lists every one of `ids` (aliases may follow).
    fn wait_for_list(&self, ids: &[&str]) {
        let started = Instant::now();
        loop {
            let list: Value = self.get("/v1/models", true).json().unwrap();
            let listed: Vec<&str> = list["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_str().unwrap())
                .collect();
            if ids.iter().all(|id| listed.contains(id)) {
                return;
            }
            assert!(started.elapsed() < BACKGROUND, "never listed: {ids:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// `GET path`, with the key when `key`.
    pub(super) fn get(&self, path: &str, key: bool) -> RawResponse {
        let bearer = self.found.bearer();
        let headers: &[&str] = if key { &[&bearer] } else { &[] };
        request(self.found.port, "GET", path, headers).unwrap()
    }

    /// `POST path` with `body`, with the key when `key`.
    pub(super) fn post(&self, path: &str, body: &str, key: bool) -> RawResponse {
        let bearer = self.found.bearer();
        let headers: &[&str] = if key { &[&bearer] } else { &[] };
        post(self.found.port, path, headers, body).unwrap()
    }

    /// `POST path` with `body`, with the key when `key`, its body read
    /// whole whether framed by `Content-Length` or chunked (a stream, or a
    /// plain reply the Gateway changed as it passed).
    pub(super) fn post_whole(&self, path: &str, body: &str, key: bool) -> RawResponse {
        let bearer = self.found.bearer();
        let headers: &[&str] = if key { &[&bearer] } else { &[] };
        self.post_whole_with(path, body, headers)
    }

    /// [`Self::post_whole`] with `headers`.
    pub(super) fn post_whole_with(&self, path: &str, body: &str, headers: &[&str]) -> RawResponse {
        let mut connection = send_post(self.found.port, path, headers, body).unwrap();
        connection.set_read_timeout(BACKGROUND).unwrap();
        let mut answer = connection.read_head().unwrap();
        let chunked = answer
            .header("transfer-encoding")
            .is_some_and(|value| value.eq_ignore_ascii_case("chunked"));
        if chunked {
            while let Some(chunk) = connection.read_chunk().unwrap() {
                answer.body.extend(chunk);
            }
        } else {
            let length = answer
                .header("content-length")
                .map_or(0, |length| length.parse().unwrap());
            answer.body = connection.take(length).unwrap();
        }
        answer
    }

    /// The requests the fake received on `path`.
    pub(super) fn received(&self, path: &str) -> Vec<RequestRecord> {
        llama::requests(&self.state)
            .unwrap_or_default()
            .into_iter()
            .filter(|request| request.path() == path)
            .collect()
    }

    /// The requests the fake Hugging Face received so far (`hosted`).
    pub(super) fn hf_requests(&self) -> Vec<RequestRecord> {
        let home = self.home.as_ref().unwrap();
        gateway_fakes::record::requests(&home.root().join("hf")).unwrap_or_default()
    }

    /// The fake's state folder, where its runs and requests are recorded.
    pub(super) fn state_dir(&self) -> PathBuf {
        self.state.clone()
    }

    /// How many times the fake model server was started to serve (its
    /// other runs, such as reading its options, left out).
    pub(super) fn starts(&self) -> usize {
        llama::runs(&self.state)
            .unwrap()
            .into_iter()
            .filter(|run| run.start.is_some())
            .count()
    }

    /// The key the fake model server was started with.
    pub(super) fn server_key(&self) -> String {
        llama::runs(&self.state)
            .unwrap()
            .into_iter()
            .find_map(|run| run.api_key)
            .unwrap()
    }

    /// Stops the Gateway and removes the test folder.
    pub(super) fn finish(mut self) {
        if let Some(gateway) = self.gateway.take() {
            gateway.kill().unwrap();
        }
        if let Some(hf) = self.hf.take() {
            hf.stop().unwrap();
        }
        if let Some(home) = self.home.take() {
            home.remove().unwrap();
        }
    }
}

/// The status, `code` and `message` of an error answer.
pub(super) fn error(answer: &RawResponse) -> (u16, String, String) {
    let body: Value = answer.json().unwrap();
    (
        answer.status,
        body["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        body["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}
