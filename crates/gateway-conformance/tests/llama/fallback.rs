//! The processor fallback (S-13.35 to S-13.40) and removing leftover
//! processor-only copies at start-up (S-1.16), checked from outside: the
//! Gateway's own llama.cpp install (the Vulkan build, chosen automatically)
//! holds the fake llama-server with empty stand-ins for llama.cpp's
//! libraries, and the fake is told to crash as a graphics driver does. A
//! processor-only copy holds no pointer file, so the fake finds its state
//! folder through `FAKE_LLAMA_SERVER_STATE_DIR`, which its model servers
//! inherit from the Gateway. Windows only: the crash codes are Windows'.
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::{BODY_LIMIT, RawResponse, post, send_post};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, fake_exe};
use gateway_fakes::FakeServer;
use gateway_fakes::github::{Asset, GithubConfig, Release};
use gateway_fakes::llama::{self, Control, RunRecord, STATE_DIR_VARIABLE, Start, VendorError};
use serde_json::{Value, json};

use super::job::settings_with_a_model;
use super::tests::{
    BACKGROUND, SERVED, TAG, asset_name, configure, github_root, installed_in, own, state,
    wait_for_log,
};
use super::update::phase;

/// Stand-ins for the Vulkan build's libraries.
pub(super) const LIBRARIES: [&str; 3] = ["ggml-base.dll", "ggml-vulkan.dll", "ggml-cpu.dll"];

/// S-13.37's warning.
const WARNING: &str = "The auto-selected Vulkan build hard-crashed (stopped making progress) during startup; retrying once with llama.cpp devices disabled";

/// The owner file of a processor-only copy (S-13.38).
const OWNER: &str = "runvil-gateway-owner.pid";

/// A start that crashes as a graphics driver does unless told
/// `--device none`.
pub(super) fn card_crash() -> Start {
    Start {
        crash_unless_device_none: true,
        ..Start::default()
    }
}

/// A test home whose own llama.cpp install (the Vulkan build, chosen
/// automatically) holds the fake llama-server and `libraries`, with the
/// local model `tiny`, the fake told `control`.
pub(super) fn home_with(test: &str, libraries: &[&str], control: &Control) -> TestHome {
    let home = TestHome::new(test).unwrap();
    let folder = own(&home).join("llama.cpp");
    installed_in(&home, &folder);
    for library in libraries {
        fs::write(folder.join(library), b"").unwrap();
    }
    settings_with_a_model(&home, "");
    llama::write_control(&state(&home), control).unwrap();
    home
}

/// Starts a Gateway whose model servers find the fake's state folder, and
/// waits until it has found llama-server.
pub(super) fn launch(home: &TestHome, command: GatewayCommand<'_>) -> (RunningGateway, Discovery) {
    let started = start_live(home, command.env(STATE_DIR_VARIABLE, state(home))).unwrap();
    wait_for_log(home, "using llama-server at");
    started
}

/// `POST /admin/load-model` for `tiny`, with room for the retries and the
/// processor replay on slow machines.
pub(super) fn load(found: &Discovery, reload: bool) -> RawResponse {
    let body = json!({"model": "tiny", "reload": reload}).to_string();
    let mut connection =
        send_post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    connection
        .set_read_timeout(Duration::from_secs(45))
        .unwrap();
    connection.read_response_within(BODY_LIMIT).unwrap()
}

/// `POST /admin/unload-model` for `tiny`.
pub(super) fn unload(found: &Discovery) {
    let body = json!({"model": "tiny"}).to_string();
    let answer = post(found.port, "/admin/unload-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// The load route's answer, checked to be 200.
pub(super) fn loaded(answer: &RawResponse) -> Value {
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

/// The fake's serving starts, in order.
pub(super) fn starts(home: &TestHome) -> Vec<RunRecord> {
    llama::runs(&state(home))
        .unwrap()
        .into_iter()
        .filter(|run| run.start.is_some())
        .collect()
}

/// Whether `run` was started on the processor (S-13.38).
pub(super) fn on_processor(run: &RunRecord) -> bool {
    let wanted = ["--gpu-layers", "0", "--fit", "off", "--device", "none"];
    let argv = &run.args.argv;
    argv.windows(wanted.len()).any(|words| words == wanted)
        && !argv.windows(2).any(|words| words == ["--fit", "on"])
}

/// Whether `name` is `llama-cpu-<16 hex digits>`.
fn is_copy_name(name: &str) -> bool {
    name.strip_prefix("llama-cpu-")
        .is_some_and(|hex| hex.len() == 16 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// The folders in `<home>/.runvil/runtime` named as processor-only copies.
pub(super) fn copies(home: &TestHome) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(own(home).join("runtime")) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().path())
        .filter(|path| is_copy_name(&path.file_name().unwrap().to_string_lossy()))
        .collect()
}

/// Waits until `check` holds.
pub(super) fn wait_until(what: &str, check: impl Fn() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < BACKGROUND, "never: {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// The file names in `folder`, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub(super) fn end(home: TestHome, gateway: RunningGateway) {
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s13_37_s13_38_s13_40_s13_41_hard_crash_replays_once_on_processor() {
    // End to end: the automatic install of a Vulkan build with its
    // libraries, then a load whose start on the card crashes with
    // 0xC0000005.
    let home = TestHome::new("s13_37_hard_crash_replays_once").unwrap();
    fs::create_dir_all(state(&home)).unwrap();
    fs::create_dir_all(github_root(&home)).unwrap();
    let exe = fake_exe("fake-llama-server").unwrap();
    let zip = llama::llama_zip_with_libraries(&exe, &state(&home), &LIBRARIES).unwrap();
    fs::write(github_root(&home).join("build.zip"), &zip).unwrap();
    let assets = SERVED
        .iter()
        .map(|backend| Asset::new(&asset_name(backend), "build.zip"))
        .collect();
    configure(
        &home,
        &GithubConfig {
            releases: vec![Release {
                tag_name: TAG.to_owned(),
                assets,
                ..Release::default()
            }],
            ..GithubConfig::default()
        },
    );
    let github = FakeServer::start(&fake_exe("fake-github").unwrap(), &github_root(&home)).unwrap();
    settings_with_a_model(&home, "");
    llama::write_control(&state(&home), &Control::every_start(card_crash())).unwrap();
    let command = GatewayCommand::new(&home).env("RUNVIL_GITHUB_API_URL", github.url());
    let (gateway, found) = launch(&home, command);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    // The replay runs from a processor-only copy without the graphics
    // libraries, with the owner file holding the Gateway's process id.
    let copy = runs[1].program.parent().unwrap().to_path_buf();
    assert_eq!(copy.parent().unwrap(), own(&home).join("runtime"));
    assert!(is_copy_name(&copy.file_name().unwrap().to_string_lossy()));
    let mut expected = vec![
        "ggml-base.dll".to_owned(),
        "ggml-cpu.dll".to_owned(),
        llama::program_name().to_owned(),
        OWNER.to_owned(),
    ];
    expected.sort();
    assert_eq!(names(&copy), expected);
    let owner = fs::read_to_string(copy.join(OWNER)).unwrap();
    assert_eq!(owner.trim(), gateway.id().to_string());
    let log = wait_for_log(&home, WARNING);
    assert!(log.contains("WARN"), "{log}");
    // Unloading stops its model server and removes the copy.
    unload(&found);
    wait_until("the copy is removed", || !copy.exists());
    gateway.kill().unwrap();
    github.stop().unwrap();
    home.remove().unwrap();
}

#[test]
fn s13_37_a_failed_replay_ends_the_load_with_its_error() {
    let control = Control::every_start(Start {
        crash_code: Some(0xC000_0005),
        ..Start::default()
    });
    let home = home_with("s13_37_a_failed_replay", &LIBRARIES, &control);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["error"]["code"], "model_load_failed", "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "never a second round: {runs:?}");
    assert!(on_processor(&runs[1]), "{runs:?}");
    wait_until("the copy is removed", || copies(&home).is_empty());
    end(home, gateway);
}

#[test]
fn s13_37_ordinary_error_exit_is_not_replayed() {
    let control = Control::every_start(Start {
        crash_at_start: Some(1),
        ..Start::default()
    });
    let home = home_with("s13_37_ordinary_error_exit", &LIBRARIES, &control);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(starts(&home).len(), 1);
    assert!(copies(&home).is_empty());
    assert!(!wait_for_log(&home, "llama-server exited during load").contains(WARNING));
    end(home, gateway);
}

/// A vendor out-of-memory line that also aborts hard at start.
const OOM: &str = "ggml_backend_vulkan_buffer_type_alloc_buffer: vulkan: out of memory";

fn oom_crash() -> Start {
    Start {
        abort_at_start: Some(OOM.to_owned()),
        ..Start::default()
    }
}

/// The `tiny` entry with `parallel = 2`, so all three retry steps apply.
fn two_slots(home: &TestHome) {
    let settings = gateway_conformance::discovery::settings_path(home);
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, format!("{text}parallel = 2\n")).unwrap();
}

#[test]
fn s12_38_s13_37_oom_hard_crashes_retry_before_replaying_on_the_processor() {
    let control = Control {
        starts: vec![
            oom_crash(),
            oom_crash(),
            oom_crash(),
            oom_crash(),
            Start::default(),
        ],
        ..Control::default()
    };
    let home = home_with("s12_38_oom_hard_crash_then_replay", &LIBRARIES, &control);
    two_slots(&home);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(
        body["fit_retries"],
        json!(["fit_off", "one_slot", "flash_attention_off"])
    );
    let runs = starts(&home);
    assert_eq!(runs.len(), 5, "{runs:?}");
    for run in &runs[..4] {
        assert!(!on_processor(run), "{runs:?}");
    }
    assert!(on_processor(&runs[4]), "{runs:?}");
    assert_eq!(copies(&home).len(), 1);
    assert!(wait_for_log(&home, WARNING).contains("WARN"));
    end(home, gateway);
}

#[test]
fn s12_38_s13_37_an_oom_hard_crash_retries_before_any_replay() {
    let control = Control {
        starts: vec![oom_crash(), Start::default()],
        ..Control::default()
    };
    let home = home_with("s12_38_oom_hard_crash_retries", &LIBRARIES, &control);
    two_slots(&home);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], Value::Null, "{body}");
    assert_eq!(body["fit_retries"], json!(["fit_off"]));
    let runs = starts(&home);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(!on_processor(&runs[0]), "{runs:?}");
    assert!(!on_processor(&runs[1]), "{runs:?}");
    assert!(copies(&home).is_empty());
    end(home, gateway);
}

#[test]
fn s12_38_a_non_hard_crash_oom_exhausts_retries_without_replay() {
    let control = Control {
        vendor_error: Some(VendorError {
            line: OOM.to_owned(),
            count: 4,
        }),
        ..Control::default()
    };
    let home = home_with("s12_38_oom_no_replay", &LIBRARIES, &control);
    two_slots(&home);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["error"]["code"], "model_load_failed");
    let runs = starts(&home);
    assert_eq!(runs.len(), 4, "{runs:?}");
    for run in &runs {
        assert!(!on_processor(run), "{runs:?}");
    }
    assert!(copies(&home).is_empty());
    end(home, gateway);
}

#[test]
fn s13_38_no_cpu_library_no_replay() {
    let control = Control::every_start(card_crash());
    let home = home_with(
        "s13_38_no_cpu_library",
        &["ggml-base.dll", "ggml-vulkan.dll"],
        &control,
    );
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(starts(&home).len(), 1);
    assert!(copies(&home).is_empty(), "{:?}", copies(&home));
    end(home, gateway);
}

#[test]
fn s13_35_a_program_named_by_the_variable_never_falls_back() {
    let control = Control::every_start(card_crash());
    let home = home_with("s13_35_named_by_the_variable", &LIBRARIES, &control);
    let program = own(&home).join("llama.cpp").join(llama::program_name());
    let command = GatewayCommand::new(&home).env("RUNVIL_LLAMA_SERVER", &program);
    let (gateway, found) = launch(&home, command);
    let answer = load(&found, false);
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(starts(&home).len(), 1);
    assert!(copies(&home).is_empty());
    end(home, gateway);
}

#[test]
fn s13_39_s13_40_kept_until_unloaded() {
    let control = Control::every_start(card_crash());
    let home = home_with("s13_39_kept_until_unloaded", &LIBRARIES, &control);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(starts(&home).len(), 2);
    // Already loaded: the same report.
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    assert_eq!(starts(&home).len(), 2);
    // A reload starts on the processor straight away, from a new copy.
    let first_copy = starts(&home)[1].program.clone();
    let body = loaded(&load(&found, true));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(on_processor(&runs[2]), "{runs:?}");
    assert_ne!(runs[2].program, first_copy);
    // The old copy went with its model server.
    let old = first_copy.parent().unwrap().to_path_buf();
    wait_until("the old copy is removed", || !old.exists());
    // Unloading forgets it: the next load tries the card again.
    unload(&found);
    let body = loaded(&load(&found, false));
    assert_eq!(body["cpu_fallback"], "vulkan_startup_crash", "{body}");
    let runs = starts(&home);
    assert_eq!(runs.len(), 5, "{runs:?}");
    assert!(!on_processor(&runs[3]), "{runs:?}");
    assert!(on_processor(&runs[4]), "{runs:?}");
    end(home, gateway);
}

#[test]
fn s13_39_s1_17_a_restart_after_dying_starts_on_the_processor() {
    let control = Control {
        starts: vec![
            card_crash(),
            Start {
                exit_after_ready_ms: Some(2000),
                ..card_crash()
            },
            card_crash(),
        ],
        ..Control::default()
    };
    let home = home_with("s13_39_a_restart_after_dying", &LIBRARIES, &control);
    let (gateway, found) = launch(&home, GatewayCommand::new(&home));
    loaded(&load(&found, false));
    wait_until("the model server dies", || phase(&found) == "failed");
    let body = json!({"model": "tiny", "messages": [{"role": "user", "content": "hi"}]});
    let answer = post(
        found.port,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let runs = starts(&home);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(on_processor(&runs[2]), "{runs:?}");
    end(home, gateway);
}

#[test]
fn s1_16_s1_1_leftover_copy_removed_only_when_owner_gone() {
    let home = home_with("s1_16_leftover_copies", &LIBRARIES, &Control::default());
    let runtime = own(&home).join("runtime");
    // A process that has ended: its id names no running process.
    let mut ended = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
    let gone = ended.id();
    ended.wait().unwrap();
    let copy = |name: &str, owner: Option<u32>| {
        let folder = runtime.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(llama::program_name()), b"program").unwrap();
        fs::write(folder.join("ggml-cpu.dll"), b"").unwrap();
        if let Some(pid) = owner {
            fs::write(folder.join(OWNER), pid.to_string()).unwrap();
        }
        folder
    };
    let removed = copy("llama-cpu-0123456789abcdef", Some(gone));
    let running = copy("llama-cpu-fedcba9876543210", Some(std::process::id()));
    let without_owner = copy("llama-cpu-00000000000000aa", None);
    let other_name = copy("llama-cpu-short", Some(gone));
    let other_folder = copy("chat-templates", Some(gone));
    let (gateway, _) = launch(&home, GatewayCommand::new(&home));
    wait_until("the leftover copy is removed", || !removed.exists());
    for kept in [&running, &without_owner, &other_name, &other_folder] {
        assert!(
            kept.join(llama::program_name()).exists(),
            "{}",
            kept.display()
        );
    }
    assert!(running.join(OWNER).exists());
    end(home, gateway);
}
