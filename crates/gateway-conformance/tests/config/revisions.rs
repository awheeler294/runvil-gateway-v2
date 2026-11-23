//! Part 37a-a: the settings' revision (E-1.1) and the revision checks on
//! settings writes (E-1.2, E-1.16's revision half). Seen from outside: the
//! `ETag` header and `revision` field of the reads, the 428, 412 and 400
//! refusals, and the staged files in the temporary home.

use std::fmt::Write as _;
use std::fs;

use gateway_conformance::GatewayCommand;
use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::{RawResponse, exchange, request};
use serde_json::{Value, json};

use super::staging::{config, dirty, file, finish, get, next, refusal, send, start};

/// The settings' revision now, as `GET /admin/config-dirty` gives it
/// (E-1.1).
pub(super) fn revision(found: &Discovery) -> String {
    get(found, "/admin/config-dirty")["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// `answer` without its `revision` (E-1.1), which must be there.
pub(super) fn bare(mut answer: Value) -> Value {
    let revision = answer.as_object_mut().unwrap().remove("revision");
    assert!(revision.as_ref().is_some_and(Value::is_string), "{answer}");
    answer
}

/// `path` with `?revision=` the revision now (E-1.2).
pub(super) fn revised(found: &Discovery, path: &str) -> String {
    format!("{path}?revision={}", revision(found))
}

/// `body` with `config` as its `config`.
fn body(config: &Value) -> String {
    json!({ "config": config }).to_string()
}

/// `config` with `local.max_loaded_models` set to `value`.
fn with_models(found: &Discovery, value: u64) -> String {
    let mut edited = config(found);
    edited["local"]["max_loaded_models"] = json!(value);
    body(&edited)
}

/// `method path` with the key, the headers `headers` and, when given, a
/// JSON `body`.
fn with_headers(
    found: &Discovery,
    method: &str,
    path: &str,
    headers: &[&str],
    body: Option<&str>,
) -> RawResponse {
    let port = found.port;
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        found.bearer()
    );
    for header in headers {
        text.push_str(header);
        text.push_str("\r\n");
    }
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

/// The revision in `answer`'s `ETag`, without its quotes.
fn etag(answer: &RawResponse) -> String {
    let tag = answer.header("etag").unwrap_or_default();
    tag.trim_matches('"').to_owned()
}

#[test]
fn e1_1_the_reads_give_the_revision_in_etag_and_body() {
    let (home, gateway, found) = start("e1_1_the_reads_give_the_revision", &file(""));
    let now = revision(&found);
    assert!(
        !now.is_empty()
            && now.len() <= 64
            && now.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
        "{now}"
    );
    for path in [
        "/admin/config",
        "/admin/config-pending",
        "/admin/config-dirty",
    ] {
        let answer = request(found.port, "GET", path, &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(
            answer.header("etag"),
            Some(format!("\"{now}\"").as_str()),
            "{path}"
        );
        assert_eq!(answer.json().unwrap()["revision"], now.as_str(), "{path}");
    }
    // The contract's profile list keeps its body; the revision is only in
    // its ETag (C-7.1).
    let profiles = request(found.port, "GET", "/admin/profiles", &[&found.bearer()]).unwrap();
    assert_eq!(etag(&profiles), now);
    assert_eq!(profiles.json().unwrap(), json!({"profiles": []}));
    finish(home, gateway);
}

#[test]
fn e1_1_staging_reverting_applying_a_hand_edit_and_a_restart_move_it() {
    let profile = "\n[[profile]]\nname = \"a\"\nmodels = []\n";
    let (home, gateway, found) = start("e1_1_what_moves_the_revision", &file(profile));
    let mut last = revision(&found);
    // The revision moves from the one just before (it comes from the
    // files' content, so going back to earlier files gives it back too:
    // decision 391).
    let mut moved = |found: &Discovery, what: &str| {
        let now = revision(found);
        assert_ne!(now, last, "{what} did not move the revision");
        last = now;
    };
    let edit = with_models(&found, 2);
    // Staging answers the new revision.
    let staged = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&edit),
    );
    assert_eq!(staged.status, 200, "{}", staged.text());
    assert_eq!(
        staged.json().unwrap()["revision"],
        revision(&found).as_str()
    );
    moved(&found, "staging");
    // Staging the same edit again changes no file: no move.
    let before = revision(&found);
    let again = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&edit),
    );
    assert_eq!(again.status, 200, "{}", again.text());
    assert_eq!(revision(&found), before);
    let reverted = send(&found, "POST", "/admin/config-revert", None);
    assert_eq!(
        reverted.json().unwrap()["revision"],
        revision(&found).as_str()
    );
    moved(&found, "a revert");
    let staged = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&with_models(&found, 3)),
    );
    assert_eq!(staged.status, 200, "{}", staged.text());
    moved(&found, "staging again");
    let applied = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(
        applied.json().unwrap()["revision"],
        revision(&found).as_str()
    );
    moved(&found, "an apply");
    // A hand edit is seen by the next read.
    let settings = settings_path(&home);
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, format!("{text}\n# a hand edit\n")).unwrap();
    moved(&found, "a hand edit");
    // Switching to a defined profile writes gateway.state.toml, not the
    // settings: no move (C-7.3).
    let before = revision(&found);
    let switched = send(
        &found,
        "POST",
        "/admin/switch-profile",
        Some(r#"{"name": "a"}"#),
    );
    assert_eq!(switched.status, 200, "{}", switched.text());
    assert!(settings.with_file_name("gateway.state.toml").is_file());
    assert_eq!(revision(&found), before);
    gateway.kill().unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    moved(&found, "a restart");
    finish(home, gateway);
}

#[test]
fn e1_2_a_hand_edit_between_the_read_and_the_write_is_412_and_kept() {
    let (home, gateway, found) = start("e1_2_a_hand_edit_between_read_and_write", &file(""));
    let read = get(&found, "/admin/config");
    let read_revision = read["revision"].as_str().unwrap().to_owned();
    let mut edited = read["config"].clone();
    edited["local"]["max_loaded_models"] = json!(2);
    // The owner edits the file by hand after the read.
    let settings = settings_path(&home);
    let hand = format!(
        "{}# the owner's hand edit\n",
        fs::read_to_string(&settings).unwrap()
    );
    fs::write(&settings, &hand).unwrap();
    let answer = send(
        &found,
        "PUT",
        &format!("/admin/config?revision={read_revision}"),
        Some(&body(&edited)),
    );
    let (status, code, _) = refusal(&answer);
    assert_eq!((status, code.as_str()), (412, "config_revision_stale"));
    // Nothing staged, and the hand edit stays.
    assert!(!dirty(&found) && !next(&home).exists());
    assert_eq!(fs::read_to_string(&settings).unwrap(), hand);
    finish(home, gateway);
}

#[test]
fn e1_2_a_write_with_no_revision_is_428_and_changes_nothing() {
    let (home, gateway, found) = start("e1_2_a_write_with_no_revision", &file(""));
    let edit = with_models(&found, 2);
    for (path, sent) in [
        ("/admin/config", Some(edit.as_str())),
        ("/admin/config-apply", None),
    ] {
        let method = if sent.is_some() { "PUT" } else { "POST" };
        for headers in [&[][..], &["If-Match: *"][..]] {
            let answer = with_headers(&found, method, path, headers, sent);
            let (status, code, message) = refusal(&answer);
            assert_eq!(
                (status, code.as_str()),
                (428, "config_revision_required"),
                "{path}"
            );
            assert_eq!(
                message,
                "Send the revision you read: If-Match: \"<revision>\" or ?revision=<revision>."
            );
            assert_eq!(
                answer.json().unwrap()["error"]["type"],
                "invalid_request_error"
            );
        }
    }
    assert!(!dirty(&found) && !next(&home).exists());
    finish(home, gateway);
}

#[test]
fn e1_2_a_stale_revision_is_412_naming_the_current_one_and_changes_nothing() {
    let (home, gateway, found) = start("e1_2_a_stale_revision", &file(""));
    let read = revision(&found);
    let first = send(
        &found,
        "PUT",
        &format!("/admin/config?revision={read}"),
        Some(&with_models(&found, 2)),
    );
    assert_eq!(first.status, 200, "{}", first.text());
    let staged = fs::read_to_string(next(&home)).unwrap();
    let now = revision(&found);
    // A second editor that read before the first staged is refused, by
    // the query or by If-Match, quoted or not.
    let edit = with_models(&found, 3);
    for (path, headers) in [
        (format!("/admin/config?revision={read}"), vec![]),
        (
            "/admin/config".to_owned(),
            vec![format!("If-Match: \"{read}\"")],
        ),
        (
            "/admin/config".to_owned(),
            vec![format!("If-Match: {read}")],
        ),
    ] {
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        let answer = with_headers(&found, "PUT", &path, &headers, Some(&edit));
        let (status, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (412, "config_revision_stale"),
            "{path}"
        );
        assert_eq!(
            message,
            format!(
                "The settings changed since you read them (now at revision {now}): read them again and redo the change."
            )
        );
        assert_eq!(answer.json().unwrap()["error"]["revision"], now.as_str());
    }
    // An apply made from the old review is refused too, and applies nothing.
    let answer = send(
        &found,
        "POST",
        &format!("/admin/config-apply?revision={read}"),
        None,
    );
    assert_eq!(refusal(&answer).0, 412);
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    assert_eq!(config(&found)["local"]["max_loaded_models"], 1);
    // A stale revert deletes nothing.
    let answer = send(
        &found,
        "POST",
        &format!("/admin/config-revert?revision={read}"),
        None,
    );
    assert_eq!(refusal(&answer).0, 412);
    assert!(dirty(&found));
    assert_eq!(revision(&found), now);
    finish(home, gateway);
}

#[test]
fn e1_2_if_match_and_the_query_must_agree() {
    let (home, gateway, found) = start("e1_2_if_match_and_the_query_must_agree", &file(""));
    let now = revision(&found);
    let tag = format!("If-Match: \"{now}\"");
    let answer = with_headers(
        &found,
        "PUT",
        "/admin/config?revision=another",
        &[&tag],
        Some(&with_models(&found, 2)),
    );
    let (status, code, _) = refusal(&answer);
    assert_eq!((status, code.as_str()), (400, "malformed_request"));
    // The same in both is fine.
    let path = format!("/admin/config?revision={now}");
    let answer = with_headers(&found, "PUT", &path, &[&tag], Some(&with_models(&found, 2)));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(dirty(&found));
    finish(home, gateway);
}

#[test]
fn e1_2_e1_16_a_revert_needs_no_revision_and_an_apply_only_the_current_one() {
    let (home, gateway, found) = start("e1_2_a_revert_needs_no_revision", &file(""));
    let staged = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&with_models(&found, 2)),
    );
    assert_eq!(staged.status, 200, "{}", staged.text());
    // A revert with no revision, as today.
    let answer = send(&found, "POST", "/admin/config-revert", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!dirty(&found));
    // Staged again; the apply with the current revision goes ahead.
    let staged = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&with_models(&found, 2)),
    );
    assert_eq!(staged.status, 200, "{}", staged.text());
    let tag = format!("If-Match: \"{}\"", revision(&found));
    let answer = with_headers(&found, "POST", "/admin/config-apply", &[&tag], None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["applied"], true);
    assert_eq!(config(&found)["local"]["max_loaded_models"], 2);
    let _ = get(&found, "/admin/config-pending");
    finish(home, gateway);
}
