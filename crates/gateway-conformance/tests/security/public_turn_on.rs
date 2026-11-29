//! Turning the public address on, from outside (S-3.21; the owner's
//! decision 621's lock lifted with the wrong-key slow-down, milestone
//! 19.1): the owner turns it on from the page by either settings route,
//! a dry run included, and a hand edit that turns it on while the Gateway
//! runs is applied by the owner only. With the stand-in `fake-cloudflared`
//! only, and no test variable.

use std::fs;

use gateway_conformance::discovery::settings_path;
use gateway_fakes::cloudflared::{self, DEFAULT_ADDRESS, TunnelConfig};
use serde_json::json;

use super::public_address::{apply, entry, nothing_staged, page, revision, stage, start_with};
use super::tests::{finish, send};

#[test]
fn s3_21_the_owner_turns_it_on_with_the_whole_document_from_the_page() {
    let (home, gateway, found, tool) =
        start_with("s3_21_owner_whole_document", &TunnelConfig::default());
    // A dry run from the page checks it and stages nothing.
    let checked = stage(&found, &page(&found), true, "&dry_run=true");
    assert_eq!(checked.status, 200, "{}", checked.text());
    assert!(nothing_staged(&found));
    // The whole document, from the page.
    let (_, mut config) = super::scopes::config(&found);
    config["server"]["public_tunnel"] = json!(true);
    let path = format!("/admin/config?revision={}", revision(&found));
    let body = json!({"config": config}).to_string();
    let mut headers = page(&found);
    headers.push("Content-Type: application/json".to_owned());
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let staged = send(&found, "PUT", &path, &headers, Some(&body));
    assert_eq!(staged.status, 200, "{}", staged.text());
    assert!(!nothing_staged(&found));
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    let now = entry(&found);
    assert_eq!(now["value"], true, "{now}");
    assert_eq!(now["state"], "running");
    assert_eq!(now["address"], DEFAULT_ADDRESS);
    assert_eq!(cloudflared::runs(&tool).unwrap().len(), 1);
    let written = fs::read_to_string(settings_path(&home)).unwrap();
    assert!(written.contains("public_tunnel = true"), "{written}");
    finish(home, gateway);
}

#[test]
fn s3_21_a_hand_edit_that_turns_it_on_is_applied_by_the_owner_only() {
    let (home, gateway, found, tool) =
        start_with("s3_21_hand_edit_applied_by_owner", &TunnelConfig::default());
    // A hand edit turns it on while the Gateway runs; an edit staged on top
    // of it keeps it on, so the apply turns it on.
    let settings = settings_path(&home);
    let written = fs::read_to_string(&settings).unwrap();
    let edited = written.replacen("[server]\n", "[server]\npublic_tunnel = true\n", 1);
    assert_ne!(edited, written, "{written}");
    fs::write(&settings, &edited).unwrap();
    let staged = stage(&found, &page(&found), true, "");
    assert_eq!(staged.status, 200, "{}", staged.text());
    // A program's key cannot apply it.
    let refused = apply(&found, &[found.bearer()]);
    assert_eq!(refused.status, 403, "{}", refused.text());
    assert_eq!(refused.json().unwrap()["error"]["code"], "sign_in_required");
    assert!(!nothing_staged(&found));
    assert_eq!(entry(&found)["state"], "off");
    assert!(cloudflared::runs(&tool).unwrap().is_empty());
    // The owner can.
    let applied = apply(&found, &page(&found));
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(entry(&found)["state"], "running");
    assert_eq!(cloudflared::runs(&tool).unwrap().len(), 1);
    finish(home, gateway);
}
