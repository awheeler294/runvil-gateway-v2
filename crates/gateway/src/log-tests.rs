use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use tracing_subscriber::fmt::MakeWriter as _;

use super::{KEPT_LOGS, Sink};
use crate::startup::places::{HOME_VARIABLE, Places};

/// A folder for one test inside the temporary folder, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "rgw-unit-log-{test}-{}-{count}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn places(&self) -> Places {
        let home = self.0.join("home").into_os_string();
        Places::from_env(|name| (name == HOME_VARIABLE).then(|| home.clone())).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let removed = fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            removed.unwrap();
            assert!(!self.0.exists());
        }
    }
}

fn write_event(sink: &Sink, text: &str) {
    let mut writer = sink.make_writer();
    writer.write_all(text.as_bytes()).unwrap();
}

/// A sink whose logging has started for `places`; the problems met.
fn started(places: &Places) -> (Sink, Vec<String>) {
    let sink = Sink::before_logging();
    let problems = sink.start(places);
    (sink, problems)
}

#[test]
fn s21_1_rotation_moves_each_log_up_and_drops_the_oldest() {
    let scratch = Scratch::new("rotation");
    let places = scratch.places();
    fs::create_dir_all(&places.logs_dir).unwrap();
    fs::write(&places.log_file, "run 0").unwrap();
    for n in 1..=KEPT_LOGS {
        fs::write(places.rotated_log(n), format!("run {n}")).unwrap();
    }
    let (sink, problems) = started(&places);
    assert!(problems.is_empty(), "{problems:?}");
    write_event(&sink, "new line\n");
    drop(sink);
    assert_eq!(fs::read_to_string(&places.log_file).unwrap(), "new line\n");
    for n in 1..=KEPT_LOGS {
        assert_eq!(
            fs::read_to_string(places.rotated_log(n)).unwrap(),
            format!("run {}", n - 1)
        );
    }
    assert!(!places.rotated_log(KEPT_LOGS + 1).exists());
}

#[test]
fn rotation_of_a_first_run_makes_a_new_log() {
    let scratch = Scratch::new("first");
    let places = scratch.places();
    let (sink, problems) = started(&places);
    assert!(problems.is_empty(), "{problems:?}");
    write_event(&sink, "hello\n");
    drop(sink);
    assert_eq!(fs::read_to_string(&places.log_file).unwrap(), "hello\n");
    assert!(!places.rotated_log(1).exists());
}

#[test]
fn s1_1_before_logging_starts_no_log_file_is_touched() {
    // D-105: a launch that lost the instance lock, or failed before step 3,
    // writes to standard error only.
    let scratch = Scratch::new("before");
    let places = scratch.places();
    fs::create_dir_all(&places.logs_dir).unwrap();
    fs::write(&places.log_file, "the running Gateway's line\n").unwrap();
    let sink = Sink::before_logging();
    write_event(&sink, "a second launch's line\n");
    drop(sink);
    assert_eq!(
        fs::read_to_string(&places.log_file).unwrap(),
        "the running Gateway's line\n"
    );
    assert!(!places.rotated_log(1).exists());
    let fresh = Scratch::new("before-fresh");
    let fresh_places = fresh.places();
    write_event(&Sink::before_logging(), "line\n");
    assert!(!fresh_places.logs_dir.exists());
}

#[test]
fn s1_1_s21_1_a_launch_that_starts_logging_late_rotates_and_shares_the_sink() {
    // A launch that waited and then took the lock starts logging then; the
    // subscriber's clone of the sink writes to the new file.
    let scratch = Scratch::new("late");
    let places = scratch.places();
    fs::create_dir_all(&places.logs_dir).unwrap();
    fs::write(&places.log_file, "previous run\n").unwrap();
    let sink = Sink::before_logging();
    let writer = sink.clone();
    write_event(&writer, "waiting\n");
    assert!(sink.start(&places).is_empty());
    assert!(sink.start(&places).is_empty(), "started once only");
    write_event(&writer, "serving\n");
    drop((sink, writer));
    assert_eq!(fs::read_to_string(&places.log_file).unwrap(), "serving\n");
    assert_eq!(
        fs::read_to_string(places.rotated_log(1)).unwrap(),
        "previous run\n"
    );
    assert!(!places.rotated_log(2).exists());
}

#[test]
fn s3_15_every_line_is_masked_with_the_secrets_known_by_then() {
    let scratch = Scratch::new("mask");
    let places = scratch.places();
    let (sink, _) = started(&places);
    let key = "f".repeat(64);
    write_event(&sink, &format!("before {key}\n"));
    sink.secrets().hide(&key);
    write_event(&sink, &format!("one {key}\ntwo Bearer abc\r\n"));
    drop(sink);
    assert_eq!(
        fs::read_to_string(&places.log_file).unwrap(),
        format!("before {key}\none <redacted>\ntwo Bearer <redacted>\n")
    );
}

#[test]
fn an_unreadable_rust_log_falls_back_to_info_with_a_warning() {
    let sink = Sink::before_logging();
    assert!(sink.subscriber(Some("debug")).1.is_none());
    assert!(sink.subscriber(Some("gateway=trace,info")).1.is_none());
    assert!(sink.subscriber(None).1.is_none());
    let (_, warning) = sink.subscriber(Some("=nonsense=="));
    assert!(warning.unwrap().contains("RUST_LOG"));
}

#[cfg(windows)]
#[test]
fn a_log_that_cannot_be_moved_aside_is_added_to_not_wiped() {
    use std::os::windows::fs::OpenOptionsExt as _;
    // FILE_SHARE_READ | FILE_SHARE_WRITE, without FILE_SHARE_DELETE: the
    // file cannot be renamed while this handle is open.
    const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
    let scratch = Scratch::new("held-log");
    let places = scratch.places();
    fs::create_dir_all(&places.logs_dir).unwrap();
    fs::write(&places.log_file, "previous run\n").unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .open(&places.log_file)
        .unwrap();
    let (sink, problems) = started(&places);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("cannot rotate")),
        "{problems:?}"
    );
    write_event(&sink, "this run\n");
    drop(sink);
    drop(held);
    assert_eq!(
        fs::read_to_string(&places.log_file).unwrap(),
        "previous run\nthis run\n"
    );
    assert!(!places.rotated_log(1).exists());
}
