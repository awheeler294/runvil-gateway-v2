//! A first run on the real network (R-47, R-44): the built Gateway, in a
//! temporary home whose settings name a Hugging Face model as a user would
//! write them, with no llama-server it could find, installs the latest
//! llama.cpp release's Vulkan or processor build from the real GitHub
//! (digest-checked; no real nvidia-smi is asked, so never a CUDA build),
//! downloads the
//! model from the real Hugging Face (about 1.32 GB in all), shows both in
//! `/admin/status` and `/admin/progress`, lists the model and answers a
//! streamed chat; started again in the same home, it downloads nothing.
//!
//! It runs only in the real suite, alone, and passes quietly unless the
//! test runner has `RUNVIL_GATEWAY_TEST_NETWORK=1`. It refuses to start with
//! less than 5 GB free. The home is the test's temporary folder, removed
//! and checked gone afterwards; the test build's safeguard and the
//! harness's folder checks run as for every test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::events::EventStream;
use gateway_conformance::http::{post_shutdown, request};
use gateway_conformance::{GatewayCommand, NETWORK_VARIABLE, RunningGateway, TestHome};
use serde_json::{Value, json};

use super::super::tests::{listening, wait_until_closed};
use super::chat::{joined, streamed, whole_stream_of};

/// The model, named by its source as the first-run file names its model.
const MODEL: &str = "ggml-org/Qwen3-1.7B-GGUF:Q4_K_M";

/// Its file on Hugging Face.
const FILE: &str = "Qwen3-1.7B-Q4_K_M.gguf";

/// The start of the llama.cpp install's progress text; the release is the
/// latest (S-13.4).
const INSTALLING: &str = "Installing llama.cpp b";

/// The download percentage in an install progress text, for the Vulkan or
/// processor build (the only builds a real-network run may take).
fn install_percent(text: &str) -> Option<u64> {
    let rest = text.strip_prefix(INSTALLING)?;
    let (_, rest) = rest
        .split_once(" (vulkan build): ")
        .or_else(|| rest.split_once(" (cpu build): "))?;
    rest.strip_suffix('%')?.parse().ok()
}

/// A small context, to keep memory low.
const CONTEXT: u32 = 4096;

/// The least free space a download may start with (R-44).
const LEAST_FREE: u64 = 5 << 30;

/// The whole test's deadline: well inside the real profile's 30-minute
/// limit, so a slow network fails the test, which then removes its home,
/// before the test runner stops it without clean-up.
const TOTAL: Duration = Duration::from_mins(22);

/// How long one wait for the progress stream may take: its heartbeat
/// comes every 15 s.
const READ: Duration = Duration::from_secs(60);

/// The free space on the drive of `path`, in bytes, as Windows reports it.
fn free_bytes(path: &Path) -> u64 {
    let script = format!(
        "[System.IO.DriveInfo]::new('{}').AvailableFreeSpace",
        path.display()
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim()
        .parse()
        .unwrap_or_else(|_| panic!("free space unknown: {text:?}"))
}

/// The Gateway's own folder in `home`.
fn own_dir(home: &TestHome) -> PathBuf {
    home.home().join(".runvil")
}

/// The downloaded model file.
fn model_file(home: &TestHome) -> PathBuf {
    own_dir(home)
        .join("models")
        .join("ggml-org")
        .join("Qwen3-1.7B-GGUF")
        .join(FILE)
}

/// The installed llama-server.
fn installed_server(home: &TestHome) -> PathBuf {
    own_dir(home).join("llama.cpp").join("llama-server.exe")
}

/// The time `path` was last written.
fn written(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

/// The model server ports named by the log files `llama-*-<port>.log`.
fn server_ports(home: &TestHome) -> Vec<u16> {
    fs::read_dir(own_dir(home).join("logs"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = name.strip_prefix("llama-")?.strip_suffix(".log")?;
            stem.rsplit('-').next()?.parse().ok()
        })
        .collect()
}

/// `GET path` with the key, as JSON.
fn get(found: &Discovery, path: &str) -> Value {
    request(found.port, "GET", path, &[&found.bearer()])
        .unwrap()
        .json()
        .unwrap()
}

/// Starts the Gateway in `home` on the real network.
fn launch(home: &TestHome) -> (RunningGateway, Discovery) {
    start_live(home, GatewayCommand::new(home).real_network()).unwrap()
}

/// Reads the progress stream until the model has downloaded, checking
/// `/admin/status` once while llama.cpp downloads and once while the model
/// does; every progress text seen.
fn follow_downloads(found: &Discovery, deadline: Instant) -> Vec<String> {
    let mut events = EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
    let downloading = format!("Downloading {MODEL} ");
    let (mut install_checked, mut download_checked) = (false, false);
    let mut seen: Vec<String> = Vec::new();
    loop {
        assert!(Instant::now() < deadline, "past the deadline: {seen:?}");
        let Some(block) = events.next_block(READ).unwrap() else {
            panic!("the progress stream ended: {seen:?}");
        };
        let Some(json) = block.strip_prefix("data: ") else {
            continue;
        };
        let event: Value = serde_json::from_str(json).unwrap();
        let text = event["text"].as_str().unwrap_or_default().to_owned();
        if !install_checked && install_percent(&text).is_some() {
            let status = get(found, "/admin/status");
            let now = status["progress"]["text"].as_str().unwrap_or_default();
            assert_eq!(status["progress"]["busy"], true, "{status}");
            assert!(now.starts_with("Installing llama.cpp"), "{status}");
            install_checked = true;
        }
        if !download_checked && text.starts_with(&downloading) {
            let status = get(found, "/admin/status");
            let now = status["progress"]["text"].as_str().unwrap_or_default();
            assert_eq!(status["progress"]["busy"], true, "{status}");
            assert_eq!(status["loading_models"], json!([MODEL]), "{status}");
            assert!(now.starts_with(&downloading), "{status}");
            download_checked = true;
        }
        let done = download_checked && !text.starts_with(&downloading);
        if seen.last() != Some(&text) {
            seen.push(text);
        }
        if done {
            break;
        }
    }
    assert!(
        install_checked,
        "llama.cpp's download never shown: {seen:?}"
    );
    let percents = |prefix: &str| {
        seen.iter()
            .filter_map(|text| text.strip_prefix(prefix)?.strip_suffix('%')?.parse().ok())
            .collect::<Vec<u64>>()
    };
    let install: Vec<u64> = seen
        .iter()
        .filter_map(|text| install_percent(text))
        .collect();
    let model = percents(&downloading);
    assert!(model.len() >= 2, "{seen:?}");
    assert!(install.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    assert!(model.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    seen
}

/// Follows the progress stream from before the start-up load until it
/// ends: something comes before `Starting <name>` (so the stream was open
/// before the load began, and would show a download), then the load, then
/// idle. Every text seen.
fn follow_start_up_load(found: &Discovery, deadline: Instant) -> Vec<String> {
    let mut events = EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
    let starting = format!("Starting {MODEL}");
    let mut texts: Vec<String> = Vec::new();
    loop {
        assert!(Instant::now() < deadline, "past the deadline: {texts:?}");
        let Some(block) = events.next_block(READ).unwrap() else {
            panic!("the progress stream ended: {texts:?}");
        };
        let Some(json) = block.strip_prefix("data: ") else {
            continue;
        };
        let event: Value = serde_json::from_str(json).unwrap();
        let text = event["text"].as_str().unwrap_or_default().to_owned();
        let idle = event == json!({"busy": false, "text": ""});
        let loaded = idle && texts.contains(&starting);
        texts.push(text);
        if loaded {
            break;
        }
    }
    let first_start = texts.iter().position(|text| *text == starting);
    assert!(first_start.is_some_and(|at| at > 0), "{texts:?}");
    texts
}

/// Checks the downloaded model file and its download record beside it
/// (S-18.1, S-18.2 step 4).
fn check_record(home: &TestHome) {
    let size = fs::metadata(model_file(home)).unwrap().len();
    assert!(size > 1 << 30, "{size}");
    let record = model_file(home).with_file_name(".runvil-Q4_K_M.json");
    let record: Value = serde_json::from_str(&fs::read_to_string(record).unwrap()).unwrap();
    let files = record["model"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{record}");
    assert_eq!(files[0]["path"], FILE, "{record}");
    assert_eq!(files[0]["size"], size, "{record}");
    let sha256 = files[0]["sha256"].as_str().unwrap_or_default();
    assert!(
        sha256.len() == 64 && sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "{record}"
    );
}

/// Waits until `/v1/models` lists the model; its entry.
fn wait_listed(home: &TestHome, found: &Discovery, deadline: Instant) -> Value {
    loop {
        let list = get(found, "/v1/models");
        if let Some(entry) = list["data"].as_array().and_then(|data| data.first()) {
            return entry.clone();
        }
        let log = fs::read_to_string(log_path(home)).unwrap_or_default();
        assert!(!log.contains(" ERROR "), "{log}");
        assert!(Instant::now() < deadline, "never listed:\n{log}");
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Stops the Gateway with `POST /shutdown` and checks it and every model
/// server it started are gone.
fn shut_down(home: &TestHome, gateway: RunningGateway, found: &Discovery) {
    let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
    assert_eq!(answer.status, 202);
    let finished = gateway.wait(Duration::from_secs(30)).unwrap();
    assert!(finished.status.success(), "{finished:?}");
    for port in server_ports(home) {
        wait_until_closed(port, Duration::from_secs(30));
    }
}

#[test]
fn s1_2_s13_41_s18_1_s18_35_c7_4_c5_1_c4_2_a_first_run_on_the_real_network_installs_downloads_and_chats_once()
 {
    if std::env::var_os(NETWORK_VARIABLE).as_deref() != Some(std::ffi::OsStr::new("1")) {
        eprintln!("skipped: set {NETWORK_VARIABLE}=1 to run it (about 1.32 GB of downloads)");
        return;
    }
    let home = TestHome::new("real_first_run_downloads").unwrap();
    let free = free_bytes(home.root());
    assert!(free >= LEAST_FREE, "only {free} bytes free: no download");
    // The settings, as a user could write them: the real Hugging Face is
    // the default, so they name none.
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"real-network-key\"\n\n\
             [[local_model]]\nname = \"{MODEL}\"\nsource = \"{MODEL}\"\ncontext = {CONTEXT}\n\n\
             [[profile]]\nname = \"default\"\nmodels = [\"{MODEL}\"]\n"
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    let started = Instant::now();
    let deadline = started + TOTAL;
    let (gateway, found) = launch(&home);
    let seen = follow_downloads(&found, deadline);
    let entry = wait_listed(&home, &found, deadline);
    eprintln!(
        "installed, downloaded and listed after {:?}; progress: {seen:?}",
        started.elapsed()
    );
    assert_eq!(entry["id"], MODEL, "{entry}");
    assert_eq!(entry["context"], CONTEXT, "{entry}");
    assert_eq!(entry["thinking"], "switchable", "{entry}");
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(log.contains("installed llama.cpp b"), "{log}");
    assert!(installed_server(&home).is_file());
    check_record(&home);
    // One streamed chat.
    let body = json!({
        "model": MODEL,
        "messages": [{"role": "user", "content": "Say hello in a few words."}],
        "stream": true,
        "chat_template_kwargs": {"enable_thinking": false},
        "max_tokens": 64,
    });
    let blocks = streamed(&found, &body.to_string());
    let reply = joined(&whole_stream_of(&blocks, MODEL), "content");
    assert!(!reply.trim().is_empty(), "{blocks:?}");
    eprintln!("reply: {reply:?}");
    // Stopped, then started again in the same home: nothing is downloaded.
    shut_down(&home, gateway, &found);
    let (model_written, server_written) = (
        written(&model_file(&home)),
        written(&installed_server(&home)),
    );
    fs::remove_file(log_path(&home)).unwrap();
    let (gateway, found) = launch(&home);
    let texts = follow_start_up_load(&found, deadline);
    let entry = wait_listed(&home, &found, deadline);
    assert_eq!(entry["id"], MODEL, "{entry}");
    // While it reads the repo's file list again (S-18.2) the summary says
    // `Downloading <name>` and `0%`; nothing more, and nothing installs.
    let checking = [
        format!("Downloading {MODEL}"),
        format!("Downloading {MODEL} 0%"),
    ];
    assert!(
        texts.iter().all(|text| !text.starts_with("Installing")
            && (!text.starts_with("Downloading") || checking.contains(text))),
        "{texts:?}"
    );
    let mut part = model_file(&home).into_os_string();
    part.push(".part");
    assert!(!Path::new(&part).exists());
    let log = fs::read_to_string(log_path(&home)).unwrap();
    assert!(!log.contains("installed llama.cpp"), "{log}");
    assert!(!log.contains("downloading"), "{log}");
    assert_eq!(written(&model_file(&home)), model_written);
    assert_eq!(written(&installed_server(&home)), server_written);
    let ports = server_ports(&home);
    assert!(ports.iter().any(|port| listening(*port)), "{ports:?}");
    eprintln!("second start: listed with nothing downloaded; progress: {texts:?}");
    shut_down(&home, gateway, &found);
    home.remove().unwrap();
}
