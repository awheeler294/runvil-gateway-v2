//! E-1.15: who staged each change; E-1.3: the review says when
//! `gateway.toml` was edited by hand since staging.

use std::fs;

use serde_json::json;

use super::{By, Kind, Who};
use crate::llama::scratch::Scratch;
use crate::settings::apply::test_home::{BASE, Home, base};
use crate::settings::stage::files;
use crate::settings::stage::review::{self, Pending};
use crate::settings::store::Store;

fn page() -> By {
    By::kind(Kind::Page)
}

fn key() -> By {
    By::kind(Kind::GatewayKey)
}

/// A path, piece by piece.
fn at(pieces: &[&str]) -> Vec<String> {
    pieces.iter().map(|piece| (*piece).to_owned()).collect()
}

#[test]
fn e1_15_a_later_write_takes_only_the_paths_it_changed() {
    let who = Who::new(&page());
    assert_eq!(who.of(&at(&["local", "max_queue"])), Some(page()));
    let who = who.after(&[at(&["local", "max_queue"])], &key());
    assert_eq!(who.of(&at(&["local", "max_queue"])), Some(key()));
    assert_eq!(who.of(&at(&["local", "max_loaded_models"])), Some(page()));
    // An entry the page added, changed inside by the key: the entry's row
    // is the key's; another entry whose name starts the same is not.
    let who = who.after(&[at(&["local_model", "m", "context"])], &key());
    assert_eq!(who.of(&at(&["local_model", "m"])), Some(key()));
    assert_eq!(who.of(&at(&["local_model", "mm"])), Some(page()));
    // Changed whole again by the page: the change inside it is dropped.
    let who = who.after(&[at(&["local_model", "m"])], &page());
    assert_eq!(who.of(&at(&["local_model", "m", "context"])), Some(page()));
    assert_eq!(
        who.later,
        [
            (at(&["local", "max_queue"]), key()),
            (at(&["local_model", "m"]), page())
        ]
    );
    // A write that changes nothing changes no one.
    assert_eq!(who.after(&[], &key()), who);
}

const DISK: &str = "config-version = 0\n";
const STAGED: &str = "config-version = 0\n\n[local]\nmax_queue = 4\n";

#[test]
fn e1_15_the_record_keeps_who_staged_and_an_older_record_still_pairs() {
    let scratch = Scratch::new("by-record");
    let settings_file = scratch.join("gateway.toml");
    fs::write(&settings_file, DISK).unwrap();
    let store = Store::new(
        scratch.join("gateway.secrets.toml"),
        scratch.join("secret.key"),
    );
    let changed = [
        at(&["local", "max_queue"]),
        at(&["local_model", "llama-3.1-8b", "context"]),
        at(&["endpoint", "a \"b\""]),
    ];
    let who = Who::new(&page()).after(&changed, &key());
    files::write_by(&settings_file, &store, (STAGED, DISK), None, &who).unwrap();
    assert_eq!(files::who_for(&settings_file, STAGED), Ok(Some(who)));
    assert!(
        files::staged_edit(&settings_file, &store)
            .unwrap()
            .is_some()
    );
    assert_eq!(files::staged_from(&settings_file, STAGED, DISK), Ok(true));
    // A record as 13.6 wrote it (decision 386): it still pairs, and the
    // review and the dirty check still answer, crediting no one.
    let older = format!(
        "# Which settings file the staged edit was made from. Written by the Gateway.\n[[edit]]\nstaged = \"{}\"\nfrom = \"{}\"\nkeys = \"none\"\n",
        files::pairing(STAGED),
        files::pairing(DISK)
    );
    fs::write(files::base_file(&settings_file), older).unwrap();
    assert_eq!(files::who_for(&settings_file, STAGED), Ok(None));
    assert!(
        files::staged_edit(&settings_file, &store)
            .unwrap()
            .is_some()
    );
    assert_eq!(files::staged_from(&settings_file, STAGED, DISK), Ok(true));
    assert!(review::dirty(&settings_file, &store).unwrap().dirty);
    drop(scratch);
}

/// Each row's path, who staged it, whether it waits for a restart and
/// whether it needs a key.
fn rows(pending: &Pending) -> Vec<(&str, Option<Kind>, bool, bool)> {
    pending
        .changes
        .iter()
        .map(|row| {
            let by = row.staged_by.as_ref().map(|by| by.kind);
            (
                row.path.as_str(),
                by,
                row.restart_required,
                row.needs_secret,
            )
        })
        .collect()
}

#[test]
fn e1_15_the_review_credits_each_row_and_marks_restarts() {
    let home = Home::new("by-review", BASE);
    home.stage_by(&base(2), &page()).unwrap();
    let mut both = base(2);
    both["stt"] = json!({"window_seconds": 20});
    home.stage_by(&both, &key()).unwrap();
    let expected = [
        ("local.max_loaded_models", Some(Kind::Page), false, false),
        ("stt.window_seconds", Some(Kind::GatewayKey), true, false),
    ];
    assert_eq!(rows(&home.review()), expected);
    // Staged again unchanged by the page: no one changes, nor the record
    // (so neither does the revision).
    let record = fs::read(files::base_file(&home.settings_file)).unwrap();
    home.stage_by(&both, &page()).unwrap();
    assert_eq!(
        fs::read(files::base_file(&home.settings_file)).unwrap(),
        record
    );
    assert_eq!(rows(&home.review()), expected);
    // Changed again by the page, the row is the page's.
    both["stt"] = json!({"window_seconds": 30});
    home.stage_by(&both, &page()).unwrap();
    assert_eq!(
        rows(&home.review())[1],
        ("stt.window_seconds", Some(Kind::Page), true, false)
    );
    // The answer shows it as the change log's `by`.
    let shown = serde_json::to_value(home.review()).unwrap();
    assert_eq!(
        shown["changes"][0]["staged_by"],
        json!({"kind": "page", "name": null, "via": "admin_api"})
    );
    drop(home.scratch);
}

#[test]
fn e1_3_the_review_says_when_gateway_toml_changed_since_staging() {
    let home = Home::new("by-hand-edit", BASE);
    assert!(!home.review().file_changed_since_staged);
    home.stage_by(&base(2), &page()).unwrap();
    assert!(!home.review().file_changed_since_staged);
    fs::write(&home.settings_file, format!("{BASE}# by hand\n")).unwrap();
    assert!(home.review().file_changed_since_staged);
    // Staged again, it is made from the file as it is now.
    home.stage_by(&base(2), &page()).unwrap();
    assert!(!home.review().file_changed_since_staged);
    drop(home.scratch);
}

#[test]
fn e1_15_an_entry_named_like_another_plus_a_dot_is_apart() {
    // `llama-3` and `llama-3.1-8b` are two entries: a change inside the
    // second is not the first's.
    let changed = [at(&["local_model", "llama-3.1-8b", "context"])];
    let who = Who::new(&page()).after(&changed, &key());
    assert_eq!(who.of(&at(&["local_model", "llama-3"])), Some(page()));
    assert_eq!(who.of(&at(&["local_model", "llama-3.1-8b"])), Some(key()));
    // The rows name the entry by its label, one piece.
    let rows = super::changed(
        &serde_json::Map::new(),
        &json!({"local_model": [{"name": "llama-3.1-8b", "context": 8192}]})
            .as_object()
            .unwrap()
            .clone(),
    );
    assert_eq!(rows, [at(&["local_model", "llama-3.1-8b"])]);
}

#[test]
fn e1_15_restaging_over_an_older_record_credits_only_what_the_caller_changed() {
    let home = Home::new("by-older", BASE);
    home.stage_by(&base(2), &page()).unwrap();
    // The record as 13.6 wrote it, keeping no one.
    home.place_next(&fs::read_to_string(home.next()).unwrap());
    assert_eq!(rows(&home.review())[0].1, None);
    let mut both = base(2);
    both["stt"] = json!({"window_seconds": 20});
    home.stage_by(&both, &key()).unwrap();
    assert_eq!(
        rows(&home.review()),
        [
            ("local.max_loaded_models", None, false, false),
            ("stt.window_seconds", Some(Kind::GatewayKey), true, false),
        ]
    );
    drop(home.scratch);
}
