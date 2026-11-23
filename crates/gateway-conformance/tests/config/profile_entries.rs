//! Milestone 14.6 (feature 37a, part 37a-g): the profile routes,
//! `POST /admin/profiles` and `/admin/profiles/{name}` (E-1.12), with the
//! rules every resource route shares (E-1.6), beside the contract's list
//! (`GET /admin/profiles`, C-7.1) and switch (C-7.3), which stay as they
//! are. Removing the saved profile leaves `gateway.state.toml` alone
//! (C-12.2). Seen from outside: the answers and the files in the
//! temporary home.

use std::fs;

use gateway_conformance::GatewayCommand;
use gateway_conformance::discovery::{settings_path, start_live};
use gateway_conformance::http::request;
use serde_json::{Value, json};

use super::aliases::{at_revision, pointers};
use super::revisions::revised;
use super::staging::{dirty, file, finish, get, home_with, next, refusal, send, start};

/// The settings file: two local models, an online one and two profiles.
fn written() -> String {
    file(
        "\n[[local_model]]\nname = \"chat\"\nsource = \"acme/Chat-GGUF:Q4_K_M\"\n\n\
         [[local_model]]\nname = \"coder\"\nsource = \"acme/Coder-GGUF:Q4_K_M\"\n\n\
         [[endpoint]]\nid = \"acme\"\nprotocol = \"openai\"\nbase_url = \"https://acme.example/v1\"\n\n\
         [[model]]\nname = \"online\"\nupstream = \"acme-large\"\nendpoints = [\"acme\"]\n\n\
         [[profile]]\nname = \"work\"\nmodels = [\"chat\", \"coder\"]\n\n\
         [[profile]]\nname = \"my evening\"\nmodels = [\"coder\"]\n",
    )
}

#[test]
fn e1_12_c7_1_one_profile_is_read_and_the_contract_list_stays_as_it_is() {
    let (home, gateway, found) = start("e1_12_c7_1_one_profile_is_read", &written());
    // The contract's list: its body only, the revision in ETag (C-7.1).
    let answer = request(found.port, "GET", "/admin/profiles", &[&found.bearer()]).unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"profiles": ["work", "my evening"]})
    );
    let answer = send(&found, "GET", "/admin/profiles/work", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(
        body,
        json!({"revision": revision,
               "profile": {"name": "work", "models": ["chat", "coder"], "pending": null},
               "running": {"name": "work", "models": ["chat", "coder"]}})
    );
    // A name with a space, as the path writes it.
    let one = get(&found, "/admin/profiles/my%20evening");
    assert_eq!(one["profile"]["models"], json!(["coder"]));
    // Names count letter case: no such profile is 404, with the list.
    for missing in ["Work", "nope"] {
        let answer = send(&found, "GET", &format!("/admin/profiles/{missing}"), None);
        let (status, code, message) = refusal(&answer);
        assert_eq!((status, code.as_str()), (404, "profile_not_found"));
        assert!(message.contains(missing), "{message}");
        assert_eq!(pointers(&answer), [""]);
    }
    finish(home, gateway);
}

#[test]
fn e1_12_e1_6_a_post_stages_a_profile_and_refuses_a_name_in_use() {
    let (home, gateway, found) = start("e1_12_e1_6_a_post_stages_a_profile", &written());
    let profile = json!({"name": "home", "models": ["chat"]});
    let sent = profile.to_string();
    let answer = send(&found, "POST", "/admin/profiles", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = send(&found, "POST", "/admin/profiles?dry_run=true", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["changes"][0]["path"], "profile.home");
    assert!(!dirty(&found));
    let answer = at_revision(&found, "POST", "/admin/profiles", "", Some(&profile));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["profile"],
        json!({"name": "home", "models": ["chat"], "pending": "added"})
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("name = \"home\""), "{staged}");
    // Staged, not applied: the contract's list is what runs.
    assert_eq!(
        get(&found, "/admin/profiles"),
        json!({"profiles": ["work", "my evening"]})
    );
    // A name a profile has, exactly: 409.
    for name in ["home", "work"] {
        let sent = json!({"name": name, "models": []});
        let answer = at_revision(&found, "POST", "/admin/profiles", "", Some(&sent));
        let (status, code, _) = refusal(&answer);
        assert_eq!((status, code.as_str()), (409, "profile_exists"), "{name}");
        assert_eq!(pointers(&answer), ["/name"]);
    }
    // S-2.5's checks refuse the rest, pointing into the profile sent.
    let cases = [
        (json!({"name": "a", "models": ["online"]}), "/models/0"),
        (
            json!({"name": "b", "models": ["chat", "nope"]}),
            "/models/1",
        ),
        (json!({"name": " c", "models": []}), "/name"),
    ];
    for (sent, pointer) in cases {
        let answer = at_revision(&found, "POST", "/admin/profiles", "", Some(&sent));
        assert_eq!(refusal(&answer).1, "config_write_rejected", "{sent}");
        assert_eq!(pointers(&answer), [pointer], "{sent}");
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    finish(home, gateway);
}

#[test]
fn e1_12_c12_2_removing_the_running_profile_needs_a_restart_and_keeps_the_selection() {
    // The running profile loads nothing, so the start loads no model.
    let text = written().replace("models = [\"chat\", \"coder\"]", "models = []");
    let home = home_with("e1_12_c12_2_removing_the_running_profile", &text);
    let state = settings_path(&home).with_file_name("gateway.state.toml");
    fs::write(&state, "active_profile = \"work\"\n").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    // A change to the running profile takes effect at the next start.
    let patch = json!({"models": ["coder"]});
    let answer = at_revision(&found, "PATCH", "/admin/profiles/work", "", Some(&patch));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["profile"]["pending"], "changed");
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(pending["changes"][0]["path"], "profile.work.models");
    assert_eq!(pending["changes"][0]["restart_required"], true);
    // No renaming.
    let sent = json!({"name": "job", "models": []});
    let answer = at_revision(&found, "PUT", "/admin/profiles/work", "", Some(&sent));
    assert_eq!(refusal(&answer).1, "malformed_request");
    assert_eq!(pointers(&answer), ["/name"]);
    // Removing it: still readable as removed, 404 to writes.
    let answer = at_revision(&found, "DELETE", "/admin/profiles/work", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["removed"],
        json!({"profile": "work"})
    );
    let read = get(&found, "/admin/profiles/work");
    assert_eq!(read["profile"]["pending"], "removed");
    let answer = at_revision(&found, "PATCH", "/admin/profiles/work", "", Some(&patch));
    assert_eq!(refusal(&answer).1, "profile_not_found");
    // Applied: the list loses it; the saved selection is left alone, so
    // the next start boots with no profile (C-12.2).
    let applied = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(applied.status, 200, "{}", applied.text());
    assert_eq!(
        get(&found, "/admin/profiles"),
        json!({"profiles": ["my evening"]})
    );
    assert_eq!(
        fs::read_to_string(&state).unwrap(),
        "active_profile = \"work\"\n"
    );
    gateway.kill().unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    assert_eq!(get(&found, "/admin/status")["profile"], Value::Null);
    finish(home, gateway);
}

#[test]
fn e1_12_e1_5_a_hand_written_profile_table_is_refused_never_dropped() {
    let (home, gateway, found) = start("e1_12_e1_5_a_hand_written_profile_table", &file(""));
    let settings = settings_path(&home);
    let hand = format!("{}\n[profile]\nname = \"x\"\nmodels = []\n", file(""));
    fs::write(&settings, &hand).unwrap();
    let sent = json!({"name": "new", "models": []});
    let answer = at_revision(&found, "POST", "/admin/profiles", "", Some(&sent));
    let (status, code, message) = refusal(&answer);
    assert_eq!(
        (status, code.as_str()),
        (422, "config_write_rejected"),
        "{message}"
    );
    assert!(message.contains("[[profile]]"), "{message}");
    assert_eq!(pointers(&answer), [""]);
    let answer = at_revision(&found, "PATCH", "/admin/profiles/x", "", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert!(!dirty(&found));
    assert_eq!(fs::read_to_string(&settings).unwrap(), hand);
    finish(home, gateway);
}
