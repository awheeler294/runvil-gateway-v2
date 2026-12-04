//! The command queue's cancel routes, `POST /admin/queue/cancel` and
//! `POST /admin/queue/cancel-pending`, and the `queue` field of
//! `GET /admin/status` they work on (S-18.36, C-8.5).

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{post, request};
use gateway_fakes::hf::{FileOptions, HfConfig};
use serde_json::{Value, json};

use super::tests::{FILE, MODEL, REPO, finish, page, refusal, row, setup, start, wait_for};

/// The second version of [`REPO`].
const SECOND: &str = "Qwen/Qwen3-4B-GGUF:Q8_0";

/// Settings that send both model files slowly, so both jobs keep running
/// for as long as a test needs.
fn slow() -> HfConfig {
    let mut config = HfConfig::default();
    for file in [FILE, "Qwen3-4B-Q8_0.gguf"] {
        config.files.insert(
            format!("{REPO}/{file}"),
            FileOptions {
                bytes_per_second: Some(20_000),
                ..FileOptions::default()
            },
        );
    }
    config
}

/// `queue` in `GET /admin/status`.
fn queue(found: &Discovery) -> Value {
    let answer = request(found.port, "GET", "/admin/status", &[&found.bearer()]).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()["queue"].clone()
}

/// `POST path` with `body` and the key.
fn send(found: &Discovery, path: &str, body: &str) -> gateway_conformance::http::RawResponse {
    post(found.port, path, &[&found.bearer()], body).unwrap()
}

#[test]
fn s18_36_the_queue_lists_running_downloads_and_cancel_stops_the_active_one() {
    let setup = setup("s18_36_cancel_the_active", 400_000, &slow(), "");
    let found = &setup.found;
    assert_eq!(queue(found), json!({"active": null, "pending": []}));
    // Nothing to cancel: false.
    let answer = send(found, "/admin/queue/cancel", "");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"cancelled": false}));
    let answer = start(found, &[&found.bearer()], &json!({"source": MODEL}));
    assert_eq!(answer.status, 202, "{}", answer.text());
    let listed = queue(found);
    assert_eq!(listed["active"]["name"], MODEL, "{listed}");
    assert!(listed["active"]["started_at"].as_u64().unwrap() > 1_700_000_000);
    assert_eq!(listed["pending"], json!([]));
    wait_for(found, 1, |row| row["bytes_done"].as_u64().unwrap() > 0);
    // Cancelled as DELETE /admin/downloads/{id} would (S-18.17).
    let answer = send(found, "/admin/queue/cancel", "");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"cancelled": true}));
    assert_eq!(row(found, 1).unwrap()["status"], "cancelled");
    assert_eq!(queue(found), json!({"active": null, "pending": []}));
    let answer = send(found, "/admin/queue/cancel", "");
    assert_eq!(answer.json().unwrap(), json!({"cancelled": false}));
    // The page's own way in works too (C-8.5).
    let [cookie, site] = page(found);
    let answer = post(found.port, "/admin/queue/cancel", &[&cookie, &site], "").unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    finish(setup);
}

#[test]
fn s18_36_cancel_pending_cancels_the_job_at_that_place() {
    let setup = setup("s18_36_cancel_pending_by_place", 400_000, &slow(), "");
    let found = &setup.found;
    let key = found.bearer();
    for source in [MODEL, SECOND] {
        let answer = start(found, &[&key], &json!({"source": source}));
        assert_eq!(answer.status, 202, "{}", answer.text());
    }
    // The job that started last is active; the other is pending.
    let listed = queue(found);
    assert_eq!(listed["active"]["name"], SECOND, "{listed}");
    let pending = listed["pending"].as_array().unwrap();
    assert_eq!(pending.len(), 1, "{listed}");
    assert_eq!(pending[0]["name"], MODEL);
    assert!(pending[0]["queued_at"].as_u64().unwrap() > 1_700_000_000);
    assert_eq!(pending[0].as_object().unwrap().len(), 2);
    // A place with no job: false, nothing cancelled.
    let answer = send(found, "/admin/queue/cancel-pending", r#"{"index": 1}"#);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"cancelled": false}));
    assert_eq!(row(found, 1).unwrap()["status"], "running");
    // Place 0 is the first job.
    let answer = send(found, "/admin/queue/cancel-pending", r#"{"index": 0}"#);
    assert_eq!(answer.json().unwrap(), json!({"cancelled": true}));
    assert_eq!(row(found, 1).unwrap()["status"], "cancelled");
    assert_eq!(row(found, 2).unwrap()["status"], "running");
    let listed = queue(found);
    assert_eq!(listed["active"]["name"], SECOND, "{listed}");
    assert_eq!(listed["pending"], json!([]));
    send(found, "/admin/queue/cancel", "");
    finish(setup);
}

#[test]
fn s18_36_cancel_pending_needs_a_whole_number_index_and_both_need_the_key() {
    let setup = setup(
        "s18_36_malformed_and_keyless",
        300,
        &HfConfig::default(),
        "",
    );
    let found = &setup.found;
    for body in [
        "",
        "not json",
        "{}",
        "[]",
        r#"{"index": -1}"#,
        r#"{"index": 1.5}"#,
        r#"{"index": "0"}"#,
        r#"{"index": null}"#,
    ] {
        let answer = send(found, "/admin/queue/cancel-pending", body);
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (400, "malformed_request"),
            "{body}"
        );
    }
    // Without the key: 401 (S-3.2), and nothing is cancelled.
    for path in ["/admin/queue/cancel", "/admin/queue/cancel-pending"] {
        let answer = post(found.port, path, &[], r#"{"index": 0}"#).unwrap();
        assert_eq!(answer.status, 401, "{path}");
    }
    finish(setup);
}
