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

#[test]
fn rotation_moves_each_log_up_and_drops_the_oldest() {
    let scratch = Scratch::new("rotation");
    let places = scratch.places();
    fs::create_dir_all(&places.logs_dir).unwrap();
    fs::write(&places.log_file, "run 0").unwrap();
    for n in 1..=KEPT_LOGS {
        fs::write(places.rotated_log(n), format!("run {n}")).unwrap();
    }
    let (sink, problems) = Sink::open(&places, true);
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
    let (sink, problems) = Sink::open(&places, true);
    assert!(problems.is_empty(), "{problems:?}");
    write_event(&sink, "hello\n");
    drop(sink);
    assert_eq!(fs::read_to_string(&places.log_file).unwrap(), "hello\n");
    assert!(!places.rotated_log(1).exists());
}

#[test]
fn without_rotation_lines_are_added_to_the_end() {
    let scratch = Scratch::new("append");
    let places = scratch.places();
    fs::create_dir_all(&places.logs_dir).unwrap();
    fs::write(&places.log_file, "earlier\n").unwrap();
    fs::write(places.rotated_log(1), "older").unwrap();
    let (sink, problems) = Sink::open(&places, false);
    assert!(problems.is_empty(), "{problems:?}");
    write_event(&sink, "later\n");
    drop(sink);
    assert_eq!(
        fs::read_to_string(&places.log_file).unwrap(),
        "earlier\nlater\n"
    );
    assert_eq!(fs::read_to_string(places.rotated_log(1)).unwrap(), "older");
}

#[test]
fn s3_15_every_line_is_masked_with_the_secrets_known_by_then() {
    let scratch = Scratch::new("mask");
    let places = scratch.places();
    let (sink, _) = Sink::open(&places, true);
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
    let scratch = Scratch::new("rustlog");
    let (sink, _) = Sink::open(&scratch.places(), true);
    assert!(sink.subscriber(Some("debug")).1.is_none());
    assert!(sink.subscriber(Some("gateway=trace,info")).1.is_none());
    assert!(sink.subscriber(None).1.is_none());
    let (_, warning) = sink.subscriber(Some("=nonsense=="));
    assert!(warning.unwrap().contains("RUST_LOG"));
}

#[test]
fn the_lock_holder_never_overwrites_lines_a_losing_launch_added() {
    let scratch = Scratch::new("holder-and-loser");
    let places = scratch.places();
    let (holder, _) = Sink::open(&places, true);
    write_event(&holder, "holder first\n");
    let (loser, _) = Sink::open(&places, false);
    write_event(&loser, "loser line\n");
    drop(loser);
    write_event(&holder, "holder second\n");
    drop(holder);
    assert_eq!(
        fs::read_to_string(&places.log_file).unwrap(),
        "holder first\nloser line\nholder second\n"
    );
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
    let (sink, problems) = Sink::open(&places, true);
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
