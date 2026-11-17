use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use super::{InstanceLock, Published, publish, take_instance_lock, withdraw};
use crate::startup::places::{HOME_VARIABLE, Places};

/// A folder for one test inside the temporary folder, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "rgw-unit-discovery-{test}-{}-{count}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn places(&self) -> Places {
        let home = self.0.join("home").into_os_string();
        let places =
            Places::from_env(|name| (name == HOME_VARIABLE).then(|| home.clone())).unwrap();
        fs::create_dir_all(&places.run_dir).unwrap();
        places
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

fn published(pid: u32) -> Published {
    Published::new(
        8081,
        "k",
        pid,
        UNIX_EPOCH + Duration::from_secs(1_757_000_000),
    )
    .unwrap()
}

#[test]
fn the_file_holds_the_contract_fields_in_order() {
    let scratch = Scratch::new("fields");
    let places = scratch.places();
    publish(&places, &published(4242)).unwrap();
    let text = fs::read_to_string(&places.discovery_file).unwrap();
    assert_eq!(
        text,
        format!(
            "{{\"port\":8081,\"api_key\":\"k\",\"pid\":4242,\"epoch\":1757000000,\"version\":\"{}\",\"started_at\":\"2025-09-04T15:33:20Z\"}}\n",
            env!("CARGO_PKG_VERSION")
        )
    );
    let leftovers: Vec<_> = fs::read_dir(&places.run_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().ends_with(".rv-tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn publishing_again_replaces_the_file() {
    let scratch = Scratch::new("replace");
    let places = scratch.places();
    publish(&places, &published(1)).unwrap();
    publish(&places, &published(2)).unwrap();
    let text = fs::read_to_string(&places.discovery_file).unwrap();
    assert!(text.contains("\"pid\":2"), "{text}");
}

#[test]
fn withdrawing_removes_only_our_own_file() {
    let scratch = Scratch::new("withdraw");
    let places = scratch.places();
    publish(&places, &published(7)).unwrap();
    assert!(!withdraw(&places, 8).unwrap());
    assert!(places.discovery_file.exists());
    assert!(withdraw(&places, 7).unwrap());
    assert!(!places.discovery_file.exists());
    assert!(!withdraw(&places, 7).unwrap());
    fs::write(&places.discovery_file, "not json").unwrap();
    assert!(!withdraw(&places, 7).unwrap());
    assert!(places.discovery_file.exists());
}

#[test]
fn the_instance_lock_is_held_once_and_released_with_its_file() {
    let scratch = Scratch::new("lock");
    let places = scratch.places();
    fs::write(&places.instance_lock, "keep").unwrap();
    let InstanceLock::Held(first) = take_instance_lock(&places.instance_lock).unwrap() else {
        panic!("the free lock was not taken");
    };
    assert!(matches!(
        take_instance_lock(&places.instance_lock).unwrap(),
        InstanceLock::HeldElsewhere
    ));
    drop(first);
    assert!(matches!(
        take_instance_lock(&places.instance_lock).unwrap(),
        InstanceLock::Held(_)
    ));
    assert_eq!(fs::read_to_string(&places.instance_lock).unwrap(), "keep");
}

#[test]
fn the_key_never_shows_in_debug_output() {
    let mut file = published(1);
    file.api_key = "hidden-key".to_owned();
    assert!(!format!("{file:?}").contains("hidden-key"));
}

#[test]
fn leftover_new_files_from_an_earlier_process_with_the_same_id_do_not_block() {
    let scratch = Scratch::new("leftover");
    let places = scratch.places();
    // A killed earlier run with this process's id may have left any of them.
    for counter in 0..64 {
        fs::write(places.discovery_temp(4242, counter), "half a file").unwrap();
    }
    publish(&places, &published(4242)).unwrap();
    let text = fs::read_to_string(&places.discovery_file).unwrap();
    assert!(text.contains("\"pid\":4242"), "{text}");
}
