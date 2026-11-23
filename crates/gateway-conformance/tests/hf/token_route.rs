//! Milestone 14.7 (feature 25, part 25a): `GET`, `PUT` and `DELETE
//! /admin/hf/token` (S-17.8). The token is staged like any setting (S-2.7,
//! with the revision, dry runs and refusals of E-1.1, E-1.2, E-1.4 and
//! E-1.5), saved encrypted at apply (S-2.13), shown only as its status and
//! hint (S-2.12), and used from the next request to Hugging Face after the
//! apply (S-2.25), never lent to a program holding the key (S-3.8) and
//! never written anywhere as text: not in the files, the answers, the log
//! or the change log.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use gateway_conformance::GatewayCommand;
use gateway_conformance::discovery::{
    Discovery, LOCK_RELEASE_TIMEOUT, lock_file_within, log_path, run_dir, start_live,
};
use gateway_conformance::http::{RawResponse, exchange};
use gateway_fakes::hf::HfConfig;
use serde_json::{Value, json};

use super::tests::{Setup, cookie, finish, get, refusal, sent, setup_with};

const NEW_TOKEN: &str = "hf_new_owner_token_route_0001";

/// `method path` with the key and, when given, a JSON `body`.
fn send(found: &Discovery, method: &str, path: &str, body: Option<&str>) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        found.bearer()
    );
    match body {
        Some(body) => write!(
            text,
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap(),
        None => text.push_str("Content-Length: 0\r\n\r\n"),
    }
    exchange(port, &text).unwrap()
}

/// The settings' revision now (E-1.1).
fn revision(found: &Discovery) -> String {
    let answer = send(found, "GET", "/admin/config-dirty", None);
    answer.json().unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// `method /admin/hf/token` at the revision now.
fn write(found: &Discovery, method: &str, body: Option<&str>) -> RawResponse {
    let path = format!("/admin/hf/token?revision={}", revision(found));
    send(found, method, &path, body)
}

/// `GET /admin/hf/token`, checked to carry the revision in its body and
/// `ETag` (E-1.1).
fn token(found: &Discovery) -> Value {
    let answer = send(found, "GET", "/admin/hf/token", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    body
}

/// What `GET /admin/hf/token` says, without the revision.
fn state(found: &Discovery) -> Value {
    let mut body = token(found);
    body.as_object_mut().unwrap().remove("revision");
    body
}

/// Whether anything is staged.
fn dirty(found: &Discovery) -> bool {
    send(found, "GET", "/admin/config-dirty", None)
        .json()
        .unwrap()["dirty"]
        == true
}

/// `POST /admin/config-apply` at the revision now: its answer.
fn apply(found: &Discovery) -> Value {
    let path = format!("/admin/config-apply?revision={}", revision(found));
    let answer = send(found, "POST", &path, None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

/// Whether any file under `folder` holds `text`; a file the running
/// Gateway keeps locked (its lock file) is skipped.
fn any_file_holds(folder: &Path, text: &str) -> bool {
    fs::read_dir(folder).unwrap().flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            return any_file_holds(&path, text);
        }
        fs::read(&path)
            .unwrap_or_default()
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    })
}

/// The `Authorization` header each search reaching the fake Hugging Face
/// carried, after a search with the page's cookie and one with the key.
fn searches_carry(setup: &Setup) -> Vec<Option<String>> {
    let before = sent(setup, "/api/models").len();
    let cookie = cookie(&setup.found);
    let page = get(
        &setup.found,
        "/admin/hf/search?q=qwen",
        &[&cookie, "Sec-Fetch-Site: same-origin"],
    );
    assert_eq!(page.status, 200, "{}", page.text());
    let key = setup.found.bearer();
    assert_eq!(
        get(&setup.found, "/admin/hf/search?q=qwen", &[&key]).status,
        200
    );
    sent(setup, "/api/models")[before..]
        .iter()
        .map(|search| search.header("authorization").map(str::to_owned))
        .collect()
}

#[test]
fn s17_8_e1_1_get_says_where_the_token_comes_from_never_its_value() {
    const FILE_TOKEN: &str = "hf_written_in_the_file_0002";
    let setup = setup_with(
        "s17_8_get_says_where_the_token_comes_from",
        &HfConfig::default(),
        &[],
        &format!("token = \"{FILE_TOKEN}\"\n"),
    );
    let read = token(&setup.found);
    assert_eq!(read["status"], "set");
    assert_eq!(read["hint"], "hf_\u{2026}0002");
    assert_eq!(read["source"], "file");
    assert_eq!(read["stored"], "missing");
    assert!(!read.to_string().contains(FILE_TOKEN));
    finish(setup);

    let setup = setup_with("s17_8_get_with_no_token", &HfConfig::default(), &[], "");
    assert_eq!(
        state(&setup.found),
        json!({"status": "missing", "hint": null, "source": null, "stored": "missing"})
    );
    finish(setup);
}

#[test]
fn s17_8_s2_25_a_token_put_is_staged_then_used_from_the_next_request_after_apply() {
    let setup = setup_with(
        "s17_8_s2_25_a_token_put_is_used_after_apply",
        &HfConfig::default(),
        &[],
        "",
    );
    let found = &setup.found;
    let body = json!({"token": format!(" '{NEW_TOKEN}' ")}).to_string();
    let answer = write(found, "PUT", Some(&body));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let staged = answer.json().unwrap();
    assert!(!staged["staged"].as_array().unwrap().is_empty());
    assert_eq!(staged["revision"].as_str().unwrap(), revision(found));
    assert!(dirty(found));
    // Nothing changes until the apply.
    assert_eq!(state(found)["status"], "missing");
    assert_eq!(searches_carry(&setup), [None, None]);
    let pending = send(found, "GET", "/admin/config-pending", None).text();
    assert!(pending.contains("hf.token"), "{pending}");

    let applied = apply(found);
    assert_eq!(applied["reloaded"], true, "{applied}");
    assert_eq!(applied["restart_required"], false, "{applied}");
    assert_eq!(
        state(found),
        json!({"status": "set", "hint": "hf_\u{2026}0001", "source": "stored", "stored": "set"})
    );
    // The page's cookie now sends the new token; the key still none.
    let bearer = format!("Bearer {NEW_TOKEN}");
    assert_eq!(searches_carry(&setup), [Some(bearer), None]);

    // DELETE stages the removal; after the apply no token is sent.
    let answer = write(found, "DELETE", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(state(found)["status"], "set");
    apply(found);
    assert_eq!(
        state(found),
        json!({"status": "missing", "hint": null, "source": null, "stored": "missing"})
    );
    assert_eq!(searches_carry(&setup), [None, None]);

    // The token was never written as text: not in a file of the home (the
    // log and the change log included), nor in an answer.
    let log = fs::read_to_string(log_path(&setup.home)).unwrap();
    assert!(!log.contains(NEW_TOKEN), "{log}");
    let change_log = send(found, "GET", "/admin/config-log", None).text();
    assert!(change_log.contains("hf.token"), "{change_log}");
    assert!(!change_log.contains(NEW_TOKEN), "{change_log}");
    assert!(!any_file_holds(&setup.home.home(), NEW_TOKEN));
    assert!(!staged.to_string().contains(NEW_TOKEN));
    finish(setup);
}

#[test]
fn s17_8_while_hf_token_decides_a_put_is_refused_and_nothing_staged() {
    const VARIABLE: &str = "hf_from_the_environment_0003";
    let setup = setup_with(
        "s17_8_while_hf_token_decides",
        &HfConfig::default(),
        &[("HF_TOKEN", VARIABLE)],
        "",
    );
    let found = &setup.found;
    assert_eq!(
        state(found),
        json!({"status": "set", "hint": "hf_\u{2026}0003", "source": "environment", "stored": "missing"})
    );
    let body = json!({"token": NEW_TOKEN}).to_string();
    let answer = write(found, "PUT", Some(&body));
    assert_eq!(
        refusal(&answer),
        (
            422,
            "set_by_environment".to_owned(),
            "The Hugging Face token is set by the environment variable HF_TOKEN.".to_owned()
        )
    );
    assert!(!dirty(found));
    // A removal is still staged; the variable is never changed.
    let answer = write(found, "DELETE", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(state(found)["source"], "environment");
    finish(setup);
}

#[test]
fn s17_8_e1_2_e1_4_bad_writes_stage_nothing_and_a_dry_run_only_shows() {
    let setup = setup_with(
        "s17_8_bad_writes_stage_nothing",
        &HfConfig::default(),
        &[],
        "",
    );
    let found = &setup.found;
    let body = json!({"token": NEW_TOKEN}).to_string();
    // The revision (E-1.2).
    let answer = send(found, "PUT", "/admin/hf/token", Some(&body));
    assert_eq!(refusal(&answer).0, 428, "{}", answer.text());
    let answer = send(found, "DELETE", "/admin/hf/token?revision=stale", None);
    assert_eq!(refusal(&answer).0, 412, "{}", answer.text());
    // The body (S-17.8).
    let long = json!({"token": "t".repeat(513)}).to_string();
    for bad in [
        "not json",
        "{}",
        r#"{"token": 7}"#,
        r#"{"token": " '' "}"#,
        long.as_str(),
    ] {
        let answer = write(found, "PUT", Some(bad));
        let (status, code, message) = refusal(&answer);
        assert_eq!((status, code.as_str()), (400, "malformed_request"), "{bad}");
        assert!(!message.contains("ttttt"), "{message}");
    }
    // A reference only by hand edit (S-2.7).
    let reference = json!({"token": "${MY_HF_TOKEN}"}).to_string();
    let answer = write(found, "PUT", Some(&reference));
    assert_eq!(refusal(&answer).0, 422, "{}", answer.text());
    let pointers: Vec<Value> = answer.json().unwrap()["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["pointer"].clone())
        .collect();
    assert!(!pointers.is_empty());
    assert!(
        pointers.iter().all(|pointer| pointer == "/token"),
        "{}",
        answer.text()
    );
    assert!(!dirty(found));
    // A dry run shows the change and stages nothing (E-1.4).
    let path = format!("/admin/hf/token?dry_run=true&revision={}", revision(found));
    let answer = send(found, "PUT", &path, Some(&body));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let run = answer.json().unwrap();
    assert_eq!(run["dry_run"], true);
    assert_eq!(run["restart_required"], false);
    let rows = run["changes"].as_array().unwrap();
    assert!(rows.iter().any(|row| row["path"] == "hf.token"), "{run}");
    assert!(!run.to_string().contains(NEW_TOKEN), "{run}");
    assert!(!dirty(found));
    assert!(!any_file_holds(&setup.home.home(), NEW_TOKEN));
    finish(setup);
}

/// `setup` with its Gateway stopped and started again with `HF_TOKEN` set
/// to `variable`, once the first one's instance lock is free.
fn restarted_with_variable(setup: Setup, variable: &str) -> Setup {
    let Setup {
        hf, gateway, home, ..
    } = setup;
    gateway.kill().unwrap();
    let lock = run_dir(&home).join("gateway.instance.lock");
    drop(
        lock_file_within(&lock, LOCK_RELEASE_TIMEOUT)
            .unwrap()
            .unwrap(),
    );
    fs::remove_file(log_path(&home)).unwrap();
    let command = GatewayCommand::new(&home).env("HF_TOKEN", variable);
    let (gateway, found) = start_live(&home, command).unwrap();
    Setup {
        hf,
        gateway,
        found,
        home,
    }
}

/// Checks a `PUT` of `"***"` is S-17.8's 422 and stages nothing.
fn stars_refused(found: &Discovery) {
    let answer = write(found, "PUT", Some(r#"{"token": "***"}"#));
    assert_eq!(
        refusal(&answer),
        (
            422,
            "set_by_environment".to_owned(),
            "The Hugging Face token is set by the environment variable HF_TOKEN.".to_owned()
        ),
        "{}",
        answer.text()
    );
    assert!(!dirty(found));
}

#[test]
fn s17_8_while_hf_token_decides_even_stars_are_refused() {
    const VARIABLE: &str = "hf_from_the_environment_0004";
    // No saved token.
    let setup = setup_with(
        "s17_8_even_stars_are_refused_none_saved",
        &HfConfig::default(),
        &[("HF_TOKEN", VARIABLE)],
        "",
    );
    stars_refused(&setup.found);
    finish(setup);

    // A saved token, then HF_TOKEN set at the next start.
    let setup = setup_with(
        "s17_8_even_stars_are_refused_one_saved",
        &HfConfig::default(),
        &[],
        "",
    );
    let body = json!({"token": NEW_TOKEN}).to_string();
    assert_eq!(write(&setup.found, "PUT", Some(&body)).status, 200);
    apply(&setup.found);
    let setup = restarted_with_variable(setup, VARIABLE);
    assert_eq!(
        state(&setup.found),
        json!({"status": "set", "hint": "hf_\u{2026}0004", "source": "environment", "stored": "set"})
    );
    stars_refused(&setup.found);
    finish(setup);
}

#[test]
fn s2_25_s2_2_after_an_apply_the_file_s_token_then_hf_token_is_used() {
    const FILE_TOKEN: &str = "hf_written_in_the_file_0005";
    const VARIABLE: &str = "hf_from_the_environment_0005";
    let setup = setup_with(
        "s2_25_file_then_hf_token_after_apply",
        &HfConfig::default(),
        &[("HF_TOKEN", VARIABLE)],
        &format!("token = \"{FILE_TOKEN}\"\n"),
    );
    let file = format!("Bearer {FILE_TOKEN}");
    assert_eq!(searches_carry(&setup), [Some(file), None]);
    // The file's token removed: HF_TOKEN decides from the next request.
    assert_eq!(write(&setup.found, "DELETE", None).status, 200);
    apply(&setup.found);
    assert_eq!(state(&setup.found)["source"], "environment");
    let variable = format!("Bearer {VARIABLE}");
    assert_eq!(searches_carry(&setup), [Some(variable), None]);
    finish(setup);
}
