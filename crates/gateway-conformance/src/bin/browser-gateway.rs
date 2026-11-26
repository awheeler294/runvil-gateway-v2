//! Starts one Gateway for one browser test (R-72; `web/tests`), with this
//! crate's harness: a [`TestHome`] of its own, the test environment, the
//! place check and the executable's test safeguard, exactly as the Rust
//! conformance tests start one.
//!
//! Usage: `browser-gateway <test name> [--real-hf] [--fake-provider]`.
//! Once the Gateway is live it prints one line of JSON, `{"port", "api_key", "pid", "root"}`,
//! then waits. When its standard input ends or gets a line, it stops the
//! Gateway by its
//! handle, removes the test folder and checks it is gone, prints
//! `{"stopped": true}` and exits with success. On any failure it prints the
//! reason to standard error and exits with failure, still stopping the
//! Gateway and removing the folder.
//!
//! It works in two processes, so that an interrupted test run leaves
//! nothing behind. The browser tests run in Node.js, which on Windows puts
//! the programs it starts in a job object that ends them, outright, when
//! Node.js ends; their own children are left out of that job. So the
//! program Node.js starts is only a relay: it starts a copy of itself with
//! `--serve`, which does the work above, and passes the copy's output out
//! and the end of its own input in. If the relay is ended outright, the
//! copy's input ends with it, and the copy cleans up.
//!
//! With `--real-hf` (PLAN-MVP2.md, milestone 7.2: the browser test against
//! the real Hugging Face) the Gateway's settings name the real Hugging Face
//! (`https://huggingface.co`) and a profile that loads nothing; GitHub
//! stays at [`NO_GITHUB`], so nothing is installed. It asks the harness
//! for the real network ([`GatewayCommand::real_network`]), which starts
//! nothing unless this program's environment has
//! [`NETWORK_VARIABLE`]` = 1`. Every folder is still checked, the test
//! build's safeguard still runs, and its downloads land in the test folder,
//! removed and checked gone as above.
//!
//! With `--fake-provider` (milestone 16.8: the end-to-end test of
//! connecting on the page) it also starts `fake-provider` (the fake
//! OpenAI-style provider of `gateway-fakes`) in the test folder. That fake
//! serves the Gateway's cloud model sheet, `RUNVIL_MODELS_SHEET_URL`, with
//! one provider, [`PROVIDER_ID`], whose `openai_base_url` is the fake
//! itself, and answers every chat with [`REPLY`]. Once the Gateway is
//! live, the connection's address is written into `gateway.toml`, as an
//! owner writes a local server's by hand: S-16.24 refuses an address on
//! this computer from a route unless that connection's address is already
//! in the file, and the Gateway does not read the file again, so the
//! connection is not in effect and the page still asks for its key. The
//! line printed then also has `"provider": {"url", "root"}`: the fake's
//! address and its folder, whose `requests.jsonl` records every request it
//! got. It is stopped before the folder is removed.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{settings_path, start_live};
use gateway_conformance::{
    GatewayCommand, HarnessError, NETWORK_VARIABLE, NO_GITHUB, TestHome, fake_exe,
    test_settings_text,
};

/// The flag that makes this program the copy that serves.
const SERVE: &str = "--serve";

/// The flag that points the Gateway at the real Hugging Face.
const REAL_HF: &str = "--real-hf";

/// The flag that adds the fake provider.
const FAKE_PROVIDER: &str = "--fake-provider";

/// The fake provider's name in the sheet, which the page uses as the
/// connection's id (S-20.20).
const PROVIDER_ID: &str = "fakeai";

/// The fake provider's answer to every chat.
const REPLY: &str = "Hello from the fake provider.";

/// How long the fake provider may take to say where it listens, and to
/// stop once its input ends.
const PROVIDER_WAIT: Duration = Duration::from_secs(20);

/// The flags of the command line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Flags {
    /// `--real-hf`.
    real_hf: bool,
    /// `--fake-provider`.
    fake_provider: bool,
}

impl Flags {
    /// The flags as command-line arguments.
    fn args(self) -> Vec<&'static str> {
        let mut args = Vec::new();
        if self.real_hf {
            args.push(REAL_HF);
        }
        if self.fake_provider {
            args.push(FAKE_PROVIDER);
        }
        args
    }
}

/// The flags in `args`, wherever they are, and the other arguments in
/// order.
fn flags_of(args: &[String]) -> (Flags, Vec<String>) {
    let mut flags = Flags::default();
    let mut rest = Vec::new();
    for arg in args {
        match arg.as_str() {
            REAL_HF => flags.real_hf = true,
            FAKE_PROVIDER => flags.fake_provider = true,
            _ => rest.push(arg.clone()),
        }
    }
    (flags, rest)
}

/// The cloud model sheet the fake provider serves (S-16.29, C-14.1): the
/// one provider, at `base_url`, with one chat model of 128K.
fn sheet_text(base_url: &str) -> String {
    let at = "2026-11-26T00:00:00Z";
    serde_json::json!({
        "schema_version": 1,
        "generated_at": at,
        "providers": {PROVIDER_ID: {
            "display_name": "Fake AI", "tier": "niche", "status": "ok",
            "fetched_at": at, "openai_base_url": base_url,
            "env_vars": [{"name": "FAKEAI_API_KEY", "role": "key", "default": null}],
            "models": [{
                "id": "fake-chat-1", "display_name": "Fake Chat 1", "family": "fake",
                "variant_of": null, "variant": null, "kind": "chat",
                "context_window": 131_072, "max_output": 8_192, "languages": [],
                "images": false, "pdf_input": false, "video_input": false,
                "audio_input": false, "batch": false, "citations": false,
                "code_execution": false, "structured_outputs": false,
                "tool_calling": false,
                "thinking": {"supported": false, "enabled": false, "adaptive": false},
                "effort_levels": [], "default_effort": null, "pricing": null,
                "deprecation": null, "released_at": "2026-11-01"
            }]
        }}
    })
    .to_string()
}

/// A file error at `path`.
fn io_error(action: &'static str, path: &Path, source: std::io::Error) -> HarnessError {
    HarnessError::Io {
        action,
        path: path.to_owned(),
        source,
    }
}

/// The running fake provider.
struct FakeProvider {
    /// Its process; its input ending stops it.
    child: Child,
    /// `http://127.0.0.1:<port>`.
    url: String,
    /// Its folder, inside the test folder.
    root: PathBuf,
}

impl FakeProvider {
    /// Starts it in `<test folder>/provider` and gives it its settings.
    fn start(home: &TestHome) -> Result<Self, HarnessError> {
        let root = home.root().join("provider");
        std::fs::create_dir_all(&root).map_err(|source| io_error("make", &root, source))?;
        let exe = fake_exe("fake-provider")?;
        let mut child = Command::new(&exe)
            .arg("--root")
            .arg(&root)
            .args(["--port", "0"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|source| io_error("start", &exe, source))?;
        let (send, receive) = mpsc::channel();
        if let Some(output) = child.stdout.take() {
            std::thread::spawn(move || {
                // The first line says where it listens; the rest is read
                // only so that its output never fills up.
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    let _ = send.send(line);
                }
            });
        }
        let first = receive.recv_timeout(PROVIDER_WAIT).unwrap_or_default();
        let Some(port) = first
            .strip_prefix("listening on http://127.0.0.1:")
            .and_then(|port| port.trim().parse::<u16>().ok())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(HarnessError::Executable(format!(
                "{} printed {first:?} instead of where it listens",
                exe.display()
            )));
        };
        let provider = Self {
            child,
            url: format!("http://127.0.0.1:{port}"),
            root,
        };
        let settings = serde_json::json!({
            "reply": REPLY,
            "rules": [{
                "method": "GET", "path_prefix": "/sheet.json", "status": 200,
                "headers": {"content-type": "application/json"},
                "body": sheet_text(&provider.base_url()),
            }],
        });
        let file = provider.root.join("fake-provider.json");
        if let Err(source) = std::fs::write(&file, settings.to_string()) {
            let _ = provider.stop();
            return Err(io_error("write", &file, source));
        }
        Ok(provider)
    }

    /// Its OpenAI-style address, as the sheet and `gateway.toml` name it.
    fn base_url(&self) -> String {
        format!("{}/v1", self.url)
    }

    /// Where the Gateway downloads the sheet from.
    fn sheet_url(&self) -> String {
        format!("{}/sheet.json", self.url)
    }

    /// Writes the connection's address into `home`'s `gateway.toml`, as an
    /// owner writes a local server's by hand (S-16.24), with no key and no
    /// models: the page connects it.
    fn write_by_hand(&self, home: &TestHome) -> Result<(), HarnessError> {
        let settings = settings_path(home);
        let text = std::fs::read_to_string(&settings)
            .map_err(|source| io_error("read", &settings, source))?;
        let text = format!(
            "{text}\n[[endpoint]]\nid = \"{PROVIDER_ID}\"\nprotocol = \"openai\"\nbase_url = \"{}\"\n",
            self.base_url()
        );
        std::fs::write(&settings, text).map_err(|source| io_error("write", &settings, source))
    }

    /// Stops it: its input ends, and if it is still running after
    /// [`PROVIDER_WAIT`], it is ended by its handle.
    fn stop(mut self) -> Result<(), HarnessError> {
        drop(self.child.stdin.take());
        let deadline = Instant::now() + PROVIDER_WAIT;
        let stopped = || {
            io_error(
                "stop",
                Path::new("fake-provider"),
                std::io::Error::other("it did not stop"),
            )
        };
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return Ok(()),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(stopped());
                }
            }
        }
    }
}

/// The real Hugging Face, as the settings name it.
const HF: &str = "https://huggingface.co";

/// The command for a Gateway in `home`: as every test's, or, with
/// `real_hf`, reaching the real Hugging Face and nothing else outside.
fn gateway_command(home: &TestHome, real_hf: bool) -> Result<GatewayCommand<'_>, HarnessError> {
    if !real_hf {
        return Ok(GatewayCommand::new(home));
    }
    let settings = settings_path(home);
    let io = |action, source| HarnessError::Io {
        action,
        path: settings.clone(),
        source,
    };
    if let Some(folder) = settings.parent() {
        std::fs::create_dir_all(folder).map_err(|source| io("make the folder of", source))?;
    }
    std::fs::write(&settings, test_settings_text(HF)).map_err(|source| io("write", source))?;
    Ok(GatewayCommand::new(home)
        .real_network()
        .env("RUNVIL_GITHUB_API_URL", NO_GITHUB))
}

/// Writes one line to standard output at once.
fn say(line: &str) -> Result<(), HarnessError> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")
        .and_then(|()| out.flush())
        .map_err(|source| HarnessError::Io {
            action: "write to",
            path: "standard output".into(),
            source,
        })
}

/// Runs the Gateway until standard input ends or gets a line, then cleans
/// up (the fake provider, when asked for, is stopped first).
fn serve(test_name: &str, flags: Flags) -> Result<(), HarnessError> {
    let home = TestHome::new(test_name)?;
    let provider = if flags.fake_provider {
        match FakeProvider::start(&home) {
            Ok(provider) => Some(provider),
            Err(error) => {
                // The folder goes even when the fake provider did not start.
                home.remove()?;
                return Err(error);
            }
        }
    } else {
        None
    };
    let ran = run(&home, flags.real_hf, provider.as_ref());
    let stopped = provider.map_or(Ok(()), FakeProvider::stop);
    home.remove()?;
    ran?;
    stopped?;
    say(&serde_json::json!({ "stopped": true }).to_string())
}

/// Starts the Gateway in `home` (with `provider`'s sheet, and its address
/// written by hand once live), says it is ready, waits for standard input,
/// and stops the Gateway.
fn run(
    home: &TestHome,
    real_hf: bool,
    provider: Option<&FakeProvider>,
) -> Result<(), HarnessError> {
    let mut command = gateway_command(home, real_hf)?;
    if let Some(provider) = provider {
        command = command.env("RUNVIL_MODELS_SHEET_URL", provider.sheet_url());
    }
    let (gateway, found) = start_live(home, command)?;
    let mut ready = serde_json::json!({
        "port": found.port,
        "api_key": found.api_key,
        "pid": found.pid,
        "root": home.root().to_string_lossy(),
    });
    let edited = provider.map_or(Ok(()), |provider| {
        ready["provider"] = serde_json::json!({
            "url": provider.url,
            "root": provider.root.to_string_lossy(),
        });
        provider.write_by_hand(home)
    });
    // A relay that is gone cannot read this; the clean-up still happens.
    let said = edited.and_then(|()| say(&ready.to_string()));
    if said.is_ok() {
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
    }
    gateway.kill()?;
    said
}

/// Starts the serving copy, passes its output out and the end of this
/// program's input in, and exits as it does.
fn relay(test_name: &str, flags: Flags) -> Result<bool, HarnessError> {
    let exe = std::env::current_exe().map_err(|source| HarnessError::Io {
        action: "find",
        path: "browser-gateway".into(),
        source,
    })?;
    let mut command = Command::new(&exe);
    command.arg(SERVE).arg(test_name).args(flags.args());
    let mut copy = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|source| HarnessError::Io {
            action: "start",
            path: exe.clone(),
            source,
        })?;
    let output = copy.stdout.take();
    let passer = std::thread::spawn(move || {
        let Some(output) = output else { return };
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if say(&line).is_err() {
                return;
            }
        }
    });
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    // Closing the copy's input tells it to stop.
    drop(copy.stdin.take());
    let status = copy.wait().map_err(|source| HarnessError::Io {
        action: "wait for",
        path: exe,
        source,
    })?;
    let _ = passer.join();
    Ok(status.success())
}

/// Program entry point.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (flags, rest) = flags_of(&args);
    if flags.real_hf && std::env::var_os(NETWORK_VARIABLE).as_deref() != Some("1".as_ref()) {
        eprintln!("browser-gateway: {REAL_HF} needs {NETWORK_VARIABLE}=1");
        return ExitCode::FAILURE;
    }
    let outcome = match rest.as_slice() {
        [flag, name] if flag == SERVE => serve(name, flags).map(|()| true),
        [name] if name != SERVE => relay(name, flags),
        _ => {
            eprintln!("usage: browser-gateway <test name> [{REAL_HF}] [{FAKE_PROVIDER}]");
            return ExitCode::FAILURE;
        }
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("browser-gateway: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Flags, PROVIDER_ID, flags_of, sheet_text};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|one| (*one).to_owned()).collect()
    }

    #[test]
    fn flags_are_read_in_any_order() {
        let (flags, rest) = flags_of(&args(&["--fake-provider", "name", "--real-hf"]));
        assert_eq!(
            flags,
            Flags {
                real_hf: true,
                fake_provider: true
            }
        );
        assert_eq!(rest, args(&["name"]));
        let (flags, rest) = flags_of(&args(&["--serve", "name"]));
        assert_eq!(flags, Flags::default());
        assert_eq!(rest, args(&["--serve", "name"]));
    }

    #[test]
    fn the_fake_sheet_names_the_fake_providers_address() {
        let sheet: serde_json::Value =
            serde_json::from_str(&sheet_text("http://127.0.0.1:5/v1")).unwrap();
        assert_eq!(sheet["schema_version"], 1);
        let provider = &sheet["providers"][PROVIDER_ID];
        assert_eq!(provider["openai_base_url"], "http://127.0.0.1:5/v1");
        assert_eq!(provider["models"][0]["kind"], "chat");
        assert!(provider["models"][0]["context_window"].as_u64().unwrap() >= 32_768);
    }
}
