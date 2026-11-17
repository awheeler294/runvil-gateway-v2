//! Starting the fake llama-server as the Gateway would, in a test folder.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gateway_fakes::llama::{self, Control};
use gateway_fakes::{FakeProcess, TestDir};

/// The key the tests give the fake in `LLAMA_API_KEY`.
pub(crate) const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The built fake.
pub(crate) fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_fake-llama-server"))
}

/// An HTTP client that never uses a proxy.
pub(crate) fn client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

/// The fake installed in a test folder: `bin/llama-server.exe` with its
/// pointer file, the state folder `state`, and a model file.
pub(crate) struct Installed {
    pub(crate) dir: TestDir,
    pub(crate) state: PathBuf,
    pub(crate) program: PathBuf,
    pub(crate) model: PathBuf,
}

impl Installed {
    pub(crate) fn new(test: &str, control: &Control) -> Self {
        let dir = TestDir::new(test).unwrap();
        let state = dir.make_dir("state").unwrap();
        let bin = dir.make_dir("bin").unwrap();
        let program = llama::install(&exe(), &bin, &state).unwrap();
        let model = dir.join("model.gguf");
        std::fs::write(&model, b"GGUF fake model").unwrap();
        llama::write_control(&state, control).unwrap();
        Self {
            dir,
            state,
            program,
            model,
        }
    }

    /// Starts it with the Gateway's fixed arguments (S-1.7), then `extra`,
    /// on a free port, with the key in `LLAMA_API_KEY`.
    pub(crate) fn start(&self, extra: &[&str]) -> Running {
        let port = llama::free_port().unwrap();
        let mut command = Command::new(&self.program);
        command
            .arg("-m")
            .arg(&self.model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--alias", "test-model", "--jinja", "--no-webui"])
            .args(extra)
            .env("LLAMA_API_KEY", KEY);
        Running {
            process: FakeProcess::spawn(command).unwrap(),
            port,
        }
    }

    /// Runs it with `args` only and waits for it to exit.
    pub(crate) fn run(&self, args: &[&str]) -> (std::process::ExitStatus, FakeProcess) {
        let mut command = Command::new(&self.program);
        command.args(args);
        let mut process = FakeProcess::spawn(command).unwrap();
        let status = process.wait(Duration::from_secs(60)).unwrap();
        (status, process)
    }

    pub(crate) fn remove(self) {
        self.dir.remove().unwrap();
    }
}

/// A started fake.
pub(crate) struct Running {
    pub(crate) process: FakeProcess,
    pub(crate) port: u16,
}

impl Running {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// `GET path` with the key; the status, or `None` without an answer.
    pub(crate) async fn get_status(&self, path: &str) -> Option<u16> {
        client()
            .get(self.url(path))
            .bearer_auth(KEY)
            .send()
            .await
            .ok()
            .map(|response| response.status().as_u16())
    }

    /// Waits until it answers `/health` at all, and returns that first
    /// answer's status.
    pub(crate) async fn wait_listening(&self) -> u16 {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(status) = self.get_status("/health").await {
                return status;
            }
            assert!(Instant::now() < deadline, "not listening");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits until `/health` answers 200.
    pub(crate) async fn wait_ready(&self) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while self.get_status("/health").await != Some(200) {
            assert!(
                Instant::now() < deadline,
                "not ready; output: {}",
                self.process.stdout()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// `POST /v1/chat/completions` with the key.
    pub(crate) async fn chat(&self, body: serde_json::Value) -> reqwest::Response {
        client()
            .post(self.url("/v1/chat/completions"))
            .bearer_auth(KEY)
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .unwrap()
    }

    pub(crate) fn stop(self) {
        self.process.kill().unwrap();
    }
}

/// Waits until `check` is true, for 30 seconds at most.
pub(crate) async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The data of each event of a streamed body.
pub(crate) fn events(body: &str) -> Vec<String> {
    body.split("\n\n")
        .filter_map(|event| event.strip_prefix("data: "))
        .map(str::to_owned)
        .collect()
}
