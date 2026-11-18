//! More of fetching one file (S-18.3 to S-18.5): a range answer that does
//! not continue the `.part` file, `.part` files and bodies longer than
//! listed, refusals that are not retried, and an empty file.

use std::fs;

use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::rule::Rule;

use super::tests::{
    FILE, MODEL, REPO, assert_downloaded, finish, hf_root, launch, part, ready_line, repo_dir,
    requests_ending, restart, setup, target, wait_for_log,
};

/// The resolve address's start, for rules.
fn resolve_prefix() -> String {
    format!("/{REPO}/resolve/")
}

#[test]
fn s18_4_a_range_answer_that_does_not_continue_the_part_file_starts_over() {
    let setup = setup(
        "s18_4_a_wrong_content_range_starts_over",
        50_000,
        &HfConfig::default(),
        "",
    );
    let home = &setup.home;
    let ranges = [
        "bytes 0-9/50000",
        "bytes 30000-30009/50000",
        "bytes 20000-20009/60000",
        "",
    ];
    for (round, content_range) in (1..).zip(ranges) {
        // The fake counts a rule's uses by its place in the list, across
        // settings changes, so each round allows one more.
        let mut rule = Rule::new(&resolve_prefix(), 206, "0123456789").times(round);
        if !content_range.is_empty() {
            rule.headers
                .insert("content-range".to_owned(), content_range.to_owned());
        }
        let config = HfConfig {
            rules: vec![rule],
            ..HfConfig::default()
        };
        hf::write_config(&hf_root(home), &config).unwrap();
        let _ = fs::remove_file(target(home));
        fs::create_dir_all(repo_dir(home)).unwrap();
        fs::write(part(home), &setup.bytes[..20_000]).unwrap();
        let before = requests_ending(home, &format!("/{FILE}")).len();
        let (gateway, _) = launch(home);
        wait_for_log(home, &ready_line(home));
        assert_downloaded(home, &setup.bytes);
        let fetched = requests_ending(home, &format!("/{FILE}"));
        let fetched = &fetched[before..];
        assert_eq!(fetched.len(), 2, "{content_range}: {fetched:?}");
        assert_eq!(fetched[0].header("range"), Some("bytes=20000-"));
        assert_eq!(fetched[1].header("range"), None, "{content_range}");
        super::tests::stop_for_restart(home, gateway);
    }
    setup.hf.stop().unwrap();
    setup.home.remove().unwrap();
}

#[test]
fn s18_4_a_part_file_longer_than_listed_is_deleted_first() {
    let setup = setup(
        "s18_4_a_long_part_file_is_deleted",
        30_000,
        &HfConfig::default(),
        "",
    );
    let home = &setup.home;
    fs::create_dir_all(repo_dir(home)).unwrap();
    fs::write(part(home), vec![7u8; 30_100]).unwrap();
    let (gateway, _) = launch(home);
    wait_for_log(home, &ready_line(home));
    assert_downloaded(home, &setup.bytes);
    let fetched = requests_ending(home, &format!("/{FILE}"));
    assert_eq!(fetched.len(), 1);
    assert_eq!(fetched[0].header("range"), None);
    finish(setup, gateway);
}

#[test]
fn s18_4_a_body_longer_than_listed_is_retried() {
    let too_long = "x".repeat(30_010);
    let config = HfConfig {
        rules: vec![Rule::new(&resolve_prefix(), 200, &too_long).times(1)],
        ..HfConfig::default()
    };
    let setup = setup("s18_4_a_long_body_is_retried", 30_000, &config, "");
    let home = &setup.home;
    let (gateway, _) = launch(home);
    let log = wait_for_log(home, &ready_line(home));
    assert!(
        log.contains(&format!(
            "downloading {FILE}: download ended early; trying again"
        )),
        "{log}"
    );
    assert_downloaded(home, &setup.bytes);
    assert_eq!(requests_ending(home, &format!("/{FILE}")).len(), 2);
    finish(setup, gateway);
}

#[test]
fn s18_4_refusals_and_not_found_are_not_retried() {
    let setup = setup(
        "s18_4_refusals_are_not_retried",
        1000,
        &HfConfig::default(),
        "",
    );
    let home = &setup.home;
    let mut gateway = None;
    for (status, text) in [
        (
            401,
            format!("Hugging Face refused access to {REPO} (401). If it is gated or private"),
        ),
        (
            403,
            format!("Hugging Face refused access to {REPO} (403). If it is gated or private"),
        ),
        (404, format!("{REPO} was not found on Hugging Face (404)")),
    ] {
        let config = HfConfig {
            rules: vec![Rule::new(&resolve_prefix(), status, "no")],
            ..HfConfig::default()
        };
        hf::write_config(&hf_root(home), &config).unwrap();
        let before = requests_ending(home, &format!("/{FILE}")).len();
        let (running, _) = match gateway.take() {
            None => launch(home),
            Some(running) => restart(home, running),
        };
        wait_for_log(home, &format!("model \"{MODEL}\": {text}"));
        assert_eq!(
            requests_ending(home, &format!("/{FILE}")).len() - before,
            1,
            "{status}"
        );
        assert!(!target(home).exists());
        gateway = Some(running);
    }
    finish(setup, gateway.unwrap());
}

#[test]
fn s18_3_an_empty_file_is_downloaded() {
    let setup = setup(
        "s18_3_an_empty_file_is_downloaded",
        0,
        &HfConfig::default(),
        "",
    );
    let home = &setup.home;
    let (gateway, _) = launch(home);
    wait_for_log(home, &ready_line(home));
    assert_downloaded(home, &[]);
    finish(setup, gateway);
}
