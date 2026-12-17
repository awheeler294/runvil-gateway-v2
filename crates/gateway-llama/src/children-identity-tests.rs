use gateway_platform::{
    RunningProcess as Running, child_started_secs as started, own_process_identity as own,
};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn sleeper() -> Command {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("ping");
        command.args(["-n", "30", "127.0.0.1"]);
        command
    } else {
        let mut command = Command::new("sleep");
        command.arg("30");
        command
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[test]
fn s1_14_the_gateways_own_start_time_is_known_and_not_in_the_future() {
    let (pid, started) = own();
    assert_eq!(pid, std::process::id());
    assert!(started > 0 && started <= now(), "{started}");
}

#[test]
fn s1_15_a_running_process_is_opened_read_and_ended_through_its_handle() {
    let mut child = sleeper().spawn().unwrap();
    let recorded = started(&child);
    assert!(recorded > 0 && recorded <= now(), "{recorded}");
    let running = Running::open(child.id(), true).unwrap();
    assert_eq!(running.started(), recorded);
    let program = running.program().unwrap();
    let expected = if cfg!(windows) { "ping.exe" } else { "sleep" };
    assert!(
        program
            .file_name()
            .unwrap()
            .to_string_lossy()
            .eq_ignore_ascii_case(expected),
        "{}",
        program.display()
    );
    assert!(!running.has_exited());
    running.end();
    assert!(running.wait_until(Instant::now() + Duration::from_secs(5)));
    child.wait().unwrap();
    // A process that has exited is not found running.
    assert!(Running::open(child.id(), false).is_none());
}
