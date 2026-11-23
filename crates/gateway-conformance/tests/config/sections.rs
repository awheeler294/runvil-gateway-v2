//! Milestone 14.4 (feature 37a, part 37a-e): the settings section routes,
//! `/admin/settings/{section}` (E-1.7), and the rules every resource route
//! shares (E-1.6): reads with the revision and each setting's staged
//! value, writes staged on top of the staged edit through the same checks
//! as `PUT /admin/config`, with the revision, dry runs, refusals pointing
//! into the body sent, keys never shown and the change log. Seen from
//! outside: the answers and the files in the temporary home.

use std::fmt::Write as _;
use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{RawResponse, exchange};
use serde_json::{Value, json};

use super::revisions::revised;
use super::staging::{dirty, file, files, finish, get, holds, next, refusal, send, stage, start};

/// `method /admin/settings/{section}` with `body`, at the revision now.
pub(super) fn write(found: &Discovery, method: &str, section: &str, body: &Value) -> RawResponse {
    let path = revised(found, &format!("/admin/settings/{section}"));
    send(found, method, &path, Some(&body.to_string()))
}

/// The pointers of a refusal's list (E-1.5), sorted.
fn pointers(answer: &RawResponse) -> Vec<String> {
    let mut found: Vec<String> = answer.json().unwrap()["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["pointer"].as_str().unwrap().to_owned())
        .collect();
    found.sort();
    found
}

#[test]
fn e1_7_e1_1_a_section_reads_each_setting_with_the_revision() {
    let (home, gateway, found) = start(
        "e1_7_e1_1_a_section_reads_each_setting",
        &file("token = \"hf_section_marker_token_0001\"\n"),
    );
    let answer = send(&found, "GET", "/admin/settings/local", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(body["section"], "local");
    let config = get(&found, "/admin/config");
    assert_eq!(
        body["settings"]["max_loaded_models"],
        config["settings"]["local.max_loaded_models"]
    );
    assert_eq!(body["settings"]["max_loaded_models"]["value"], 1);
    assert!(body["settings"].get("local.max_loaded_models").is_none());
    let hf = get(&found, "/admin/settings/hf");
    let token = &hf["settings"]["token"];
    assert_eq!(token["status"], "set");
    assert!(token.get("value").is_none());
    assert!(!hf.to_string().contains("hf_section_marker_token_0001"));
    let search = get(&found, "/admin/settings/tools.web_search");
    assert_eq!(search["settings"]["max_count"]["default"], 20);
    for section in ["server", "timeouts", "downloads", "ui", "stt"] {
        let read = get(&found, &format!("/admin/settings/{section}"));
        assert_eq!(read["section"], section);
        assert!(
            !read["settings"].as_object().unwrap().is_empty(),
            "{section}"
        );
    }
    finish(home, gateway);
}

#[test]
fn e1_7_an_unknown_section_is_404_listing_the_sections() {
    let (home, gateway, found) = start("e1_7_an_unknown_section_is_404", &file(""));
    for (method, body) in [("GET", None), ("PUT", Some("{}")), ("PATCH", Some("{}"))] {
        let answer = send(&found, method, "/admin/settings/tools", body);
        let (status, code, message) = refusal(&answer);
        assert_eq!((status, code.as_str()), (404, "settings_section_not_found"));
        assert!(
            message.contains("server, timeouts, local, downloads, hf, ui, stt, tools.web_search"),
            "{message}"
        );
        assert_eq!(
            answer.json().unwrap()["error"]["type"],
            "invalid_request_error"
        );
        assert_eq!(pointers(&answer), [""]);
    }
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn e1_6_e1_7_a_patch_stages_on_top_of_the_staged_edit() {
    let (home, gateway, found) = start("e1_6_e1_7_a_patch_stages_on_top", &file(""));
    let mut config = get(&found, "/admin/config")["config"].clone();
    config["local"]["max_loaded_models"] = json!(2);
    assert_eq!(stage(&found, &config).status, 200);
    let answer = write(
        &found,
        "PATCH",
        "timeouts",
        &json!({"load_stall_seconds": 30}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["section"], "timeouts");
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["revision"],
        get(&found, "/admin/config-dirty")["revision"]
    );
    assert_eq!(body["settings"]["load_stall_seconds"]["staged"], 30);
    assert_eq!(body["settings"]["load_stall_seconds"]["value"], 600);
    assert!(body["settings"]["load_max_seconds"].get("staged").is_none());
    let rows: Vec<String> = get(&found, "/admin/config-pending")["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["path"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        rows,
        ["local.max_loaded_models", "timeouts.load_stall_seconds"]
    );
    let local = get(&found, "/admin/settings/local");
    assert_eq!(local["settings"]["max_loaded_models"]["staged"], 2);
    // The owner's comment and layout are kept in the staged file.
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.starts_with("# The owner's comment."), "{staged}");
    // A merge patch is read as one whatever its JSON type: null removes.
    let port = found.port;
    let sent = r#"{"load_stall_seconds": null}"#;
    let mut text = format!(
        "PATCH {} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{}\r\n",
        revised(&found, "/admin/settings/timeouts"),
        found.bearer()
    );
    write!(
        text,
        "Content-Type: application/merge-patch+json\r\nContent-Length: {}\r\n\r\n{sent}",
        sent.len()
    )
    .unwrap();
    let answer = exchange(port, &text).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("load_stall_seconds"), "{staged}");
    assert!(staged.contains("max_loaded_models = 2"), "{staged}");
    finish(home, gateway);
}

#[test]
fn e1_7_a_put_replaces_the_section_keeping_settings_only_a_hand_edit_changes() {
    let (home, gateway, found) = start(
        "e1_7_a_put_replaces_the_section",
        &file("").replace("[local]\n", "[local]\nmax_queue = 8\n"),
    );
    let answer = write(&found, "PUT", "server", &json!({"max_request_mb": 128}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["settings"]["max_request_mb"]["staged"],
        128
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("bind = \"127.0.0.1:0\""), "{staged}");
    assert!(staged.contains(super::staging::KEY), "the key is kept");
    assert!(staged.contains("max_request_mb = 128"), "{staged}");
    // Left out: back to the default.
    let answer = write(&found, "PUT", "local", &json!({}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["settings"]["max_queue"]["staged"], Value::Null);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("max_queue"), "{staged}");
    assert!(
        staged.contains("max_request_mb = 128"),
        "on top of the staged edit"
    );
    // A hand-edit-only setting sent changed is refused, pointing at it.
    let answer = write(&found, "PUT", "server", &json!({"bind": "127.0.0.1:9"}));
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/bind"]);
    finish(home, gateway);
}

#[test]
fn e1_2_e1_4_section_writes_need_the_revision_and_take_a_dry_run() {
    let (home, gateway, found) = start("e1_2_e1_4_section_writes", &file(""));
    let sent = json!({"max_loaded_models": 4}).to_string();
    let answer = send(&found, "PATCH", "/admin/settings/local", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = send(
        &found,
        "PATCH",
        "/admin/settings/local?revision=0123456789abcdef0123456789abcdef",
        Some(&sent),
    );
    assert_eq!(refusal(&answer).0, 412);
    let before = get(&found, "/admin/config-dirty")["revision"].clone();
    let answer = send(
        &found,
        "PATCH",
        "/admin/settings/local?dry_run=true",
        Some(&sent),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["dry_run"], true);
    assert_eq!(body["revision"], before);
    assert_eq!(body["changes"][0]["path"], "local.max_loaded_models");
    assert_eq!(body["changes"][0]["pending"], 4);
    assert!(!dirty(&found));
    let answer = send(
        &found,
        "PATCH",
        "/admin/settings/local?import=true",
        Some(&sent),
    );
    assert_eq!(refusal(&answer).0, 400);
    for bad in ["[1]", "not json"] {
        let path = revised(&found, "/admin/settings/local");
        let answer = send(&found, "PATCH", &path, Some(bad));
        assert_eq!(refusal(&answer).1, "malformed_request", "{bad}");
    }
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn e1_5_a_refused_section_write_points_into_its_body_and_stages_nothing() {
    let (home, gateway, found) = start("e1_5_a_refused_section_write", &file(""));
    let answer = write(
        &found,
        "PATCH",
        "local",
        &json!({"max_loaded_models": -1, "co_residency": "sometimes"}),
    );
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(
        message.contains("local.co_residency must be off, fit, or always"),
        "{message}"
    );
    assert_eq!(pointers(&answer), ["/co_residency", "/max_loaded_models"]);
    // A reference may not be added by a write (decisions 398, 406).
    let answer = write(&found, "PATCH", "hf", &json!({"token": "${SECTION_TOKEN}"}));
    assert_eq!(refusal(&answer).0, 422);
    assert!(!answer.text().contains("SECTION_TOKEN_VALUE"));
    assert!(!dirty(&found));
    finish(home, gateway);
}

#[test]
fn s2_12_e1_6_e1_19_a_key_written_to_a_section_is_never_shown_and_is_logged() {
    let (home, gateway, found) = start("s2_12_e1_6_e1_19_a_key_written", &file(""));
    let marker = "hf_section_written_marker_0002";
    let answer = write(&found, "PATCH", "hf", &json!({"token": marker}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["settings"]["token"]["staged"], "***");
    assert!(body["settings"]["token"].get("value").is_none());
    assert!(!answer.text().contains(marker));
    let log = get(&found, "/admin/config-log");
    let entry = &log["entries"][0];
    assert_eq!(entry["action"], "stage");
    assert_eq!(entry["by"]["kind"], "gateway_key");
    assert!(!log.to_string().contains(marker));
    let read = get(&found, "/admin/settings/hf");
    assert!(!read.to_string().contains(marker));
    for (path, bytes) in files(settings_path(&home).parent().unwrap()) {
        assert!(!holds(&bytes, marker), "{}", path.display());
    }
    finish(home, gateway);
}
