//! The record of running model servers, `<home>/.runvil/run/
//! gateway.children.json` (S-1.14): an entry from the start of each model
//! server to its stop (S-1.20) or noticed death (S-1.18); and the stop, at
//! start-up, of the model servers an earlier Gateway left (S-1.15), with
//! processes the test started standing in for them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use gateway_conformance::TestHome;
use gateway_conformance::http::{post, post_shutdown};
use gateway_conformance::process::{started_seconds, started_seconds_of};
use gateway_fakes::llama::{Control, Start};
use serde_json::{Value, json};

use super::tests::{
    finish, get, launch, setup, wait_for_list, wait_for_log, wait_for_runs, wait_until,
};

/// The record's place.
pub(super) fn record_path(home: &TestHome) -> PathBuf {
    home.home()
        .join(".runvil")
        .join("run")
        .join("gateway.children.json")
}

/// The record's entries; none when it is missing or unreadable.
pub(super) fn entries(home: &TestHome) -> Vec<Value> {
    fs::read(record_path(home))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value["model_servers"].as_array().cloned())
        .unwrap_or_default()
}

/// Waits until the record has `n` entries; them then.
pub(super) fn wait_for_entries(home: &TestHome, n: usize) -> Vec<Value> {
    wait_until(&format!("{n} entries in the record"), || {
        let now = entries(home);
        (now.len() == n).then_some(now)
    })
}

/// `path` resolved, or as it is.
fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// No temporary file is left beside the record.
fn no_temporary_files(home: &TestHome) {
    let run = record_path(home).parent().unwrap().to_owned();
    for entry in fs::read_dir(run).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(
            !name.starts_with("gateway.children.json."),
            "left behind: {name}"
        );
    }
}

#[test]
fn s1_14_s1_20_s1_24_a_model_server_is_recorded_from_its_start_until_the_gateway_stops_it() {
    let control = Control::every_start(Start {
        load_until_released: true,
        ..Start::default()
    });
    let setup = setup("the_record_of_model_servers", &control, &[("m", "")], "");
    let (gateway, found) = launch(&setup);
    let run = wait_for_runs(&setup, 1).remove(0);
    // Recorded before it is ready.
    let entry = wait_for_entries(&setup.home, 1).remove(0);
    assert_eq!(get(&found, "/admin/status")["loading_models"], json!(["m"]));
    assert_eq!(entry["gateway_pid"], json!(gateway.id()));
    assert_eq!(
        entry["gateway_started"],
        json!(started_seconds(gateway.id()).unwrap())
    );
    assert_eq!(entry["pid"], json!(run.pid));
    let started = started_seconds(run.pid).unwrap();
    assert_ne!(started, 0);
    assert_eq!(entry["started"], json!(started));
    let program = PathBuf::from(entry["program"].as_str().unwrap());
    assert_eq!(resolved(&program), resolved(&setup.program));
    no_temporary_files(&setup.home);
    let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
    assert_eq!(answer.status, 202);
    assert!(
        gateway
            .wait(Duration::from_secs(30))
            .unwrap()
            .status
            .success()
    );
    assert_eq!(entries(&setup.home), Vec::<Value>::new());
    no_temporary_files(&setup.home);
    setup.home.remove().unwrap();
}

#[test]
fn s1_14_s1_18_a_model_server_that_dies_keeps_its_entry_only_until_the_gateway_notices() {
    let control = Control::every_start(Start {
        exit_after_ready_ms: Some(1500),
        ..Start::default()
    });
    let setup = setup("a_dead_model_servers_entry", &control, &[("m", "")], "");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    wait_for_list(&found, &[]);
    wait_for_entries(&setup.home, 0);
    finish(setup, gateway);
}

#[test]
fn s1_14_s10_8_unloading_a_model_removes_its_entry() {
    let setup = setup(
        "an_unloaded_models_entry",
        &Control::default(),
        &[("m", "")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    assert_eq!(entries(&setup.home).len(), 1);
    let answer = post(
        found.port,
        "/admin/unload-model",
        &[&found.bearer()],
        &json!({"model": "m"}).to_string(),
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(entries(&setup.home), Vec::<Value>::new());
    finish(setup, gateway);
}

/// A process the test starts, running for a minute unless ended: a
/// stand-in for a model server.
fn sleeper() -> Child {
    let mut command = Command::new(sleeper_program());
    if cfg!(windows) {
        command.args(["-n", "60", "127.0.0.1"]);
    } else {
        command.arg("60");
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// The sleeper's program: `PING.EXE` on Windows, `/bin/sleep` elsewhere.
fn sleeper_program() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap();
        PathBuf::from(root).join("System32").join("PING.EXE")
    } else {
        PathBuf::from("/bin/sleep")
    }
}

/// A record entry for the process `pid`, started at `started`, running
/// `program`, of a Gateway no longer running (process id 0 with start time
/// 1 never is one).
fn leftover(pid: u32, started: u64, program: &Path) -> Value {
    json!({
        "gateway_pid": 0,
        "gateway_started": 1,
        "pid": pid,
        "started": started,
        "program": program,
    })
}

/// Whether `child` still runs after a moment; it is ended either way.
fn still_running(mut child: Child) -> bool {
    std::thread::sleep(Duration::from_millis(100));
    let running = child.try_wait().unwrap().is_none();
    if running {
        child.kill().unwrap();
    }
    child.wait().unwrap();
    running
}

/// Whether `child` ends within `limit`; it is ended either way.
fn stops_within(mut child: Child, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn s1_15_s1_1_a_start_stops_only_provable_leftovers_of_gateways_no_longer_running() {
    // No local models at all: the leftovers are still looked at.
    let setup = setup("leftover_model_servers", &Control::default(), &[], "");
    let sleep = sleeper_program();
    let (ours, recycled, unknown, stranger) = (sleeper(), sleeper(), sleeper(), sleeper());
    let (other_gateway, its_server) = (sleeper(), sleeper());
    let all = [
        &ours,
        &recycled,
        &unknown,
        &stranger,
        &other_gateway,
        &its_server,
    ];
    let ids: Vec<u32> = all.iter().map(|child| child.id()).collect();
    let started: Vec<u64> = started_seconds_of(&ids)
        .into_iter()
        .map(Option::unwrap)
        .collect();
    let kept = json!({
        "gateway_pid": ids[4],
        "gateway_started": started[4],
        "pid": ids[5],
        "started": started[5],
        "program": sleep,
    });
    let record = json!({"model_servers": [
        leftover(ids[0], started[0], &sleep),
        // Its process id given to another process.
        leftover(ids[1], started[1] - 5, &sleep),
        leftover(ids[2], 0, &sleep),
        // Another program.
        leftover(ids[3], started[3], &setup.program),
        kept,
    ]});
    fs::create_dir_all(record_path(&setup.home).parent().unwrap()).unwrap();
    fs::write(record_path(&setup.home), record.to_string()).unwrap();
    let (gateway, _found) = launch(&setup);
    wait_for_log(
        &setup.home,
        "stopped 1 model server(s) left running by an earlier Gateway",
    );
    wait_until("the record rewritten", || {
        (entries(&setup.home) == vec![kept.clone()]).then_some(())
    });
    assert!(stops_within(ours, Duration::from_secs(5)));
    assert!(still_running(recycled));
    assert!(still_running(unknown));
    assert!(still_running(stranger));
    assert!(still_running(its_server));
    assert!(still_running(other_gateway));
    finish(setup, gateway);
}

#[test]
fn s1_14_s1_15_an_unreadable_record_counts_as_empty_and_is_replaced() {
    let setup = setup(
        "an_unreadable_record",
        &Control::default(),
        &[("m", "")],
        "",
    );
    fs::create_dir_all(record_path(&setup.home).parent().unwrap()).unwrap();
    fs::write(record_path(&setup.home), b"{\"model_servers\": [ half").unwrap();
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &["m"]);
    let run = wait_for_runs(&setup, 1).remove(0);
    let now = wait_for_entries(&setup.home, 1);
    assert_eq!(now[0]["pid"], json!(run.pid));
    finish(setup, gateway);
}
