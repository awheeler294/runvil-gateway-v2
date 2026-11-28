//! Milestone 17.8 (Profiles as its own menu item): the calls the Profiles
//! screen makes (S-20.22, S-20.5), seen from outside. A profile is staged by
//! sending the whole settings to `PUT /admin/config` with the revision
//! (S-2.7, S-20.21); until Apply it is not in `GET /admin/profiles` and
//! cannot be chosen (C-7.1, C-7.3; the old bug
//! https://github.com/cppalliance/runvil-gateway/issues/30); after Apply it
//! is listed and can be, `GET /admin/config-pending` naming it as the
//! saved selection ("Starts next time") while `GET /admin/status` keeps the
//! running one ("Active"). Renaming the saved profile leaves the selection
//! naming a profile that is gone (C-12.2), which the screen warns about;
//! `"profile": null` removes every profile.

use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::{RawResponse, post};
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
use serde_json::{Value, json};

use super::staging::{config, file, finish, get, home_with, refusal, revised, send, stage};

/// Two local models and two profiles; the running one loads nothing.
fn written() -> String {
    file(
        "\n[[local_model]]\nname = \"chat\"\nsource = \"acme/Chat-GGUF:Q4_K_M\"\n\n\
         [[local_model]]\nname = \"coder\"\nsource = \"acme/Coder-GGUF:Q4_K_M\"\n\n\
         [[profile]]\nname = \"work\"\nmodels = []\n\n\
         [[profile]]\nname = \"evening\"\nmodels = [\"coder\"]\n",
    )
}

/// A Gateway for `test` started with the saved selection `work`.
fn started(test: &str) -> (TestHome, RunningGateway, Discovery) {
    let home = home_with(test, &written());
    let state = settings_path(&home).with_file_name("gateway.state.toml");
    fs::write(&state, "active_profile = \"work\"\n").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found)
}

fn switch(found: &Discovery, name: &str) -> RawResponse {
    let body = json!({ "name": name }).to_string();
    post(
        found.port,
        "/admin/switch-profile",
        &[&found.bearer()],
        &body,
    )
    .unwrap()
}

fn apply(found: &Discovery) {
    let applied = send(found, "POST", &revised(found, "/admin/config-apply"), None);
    assert_eq!(applied.status, 200, "{}", applied.text());
}

fn saved(found: &Discovery) -> Value {
    get(found, "/admin/config-pending")["profile"]["active_profile"].clone()
}

#[test]
fn s20_22_c7_3_a_profile_staged_with_the_whole_settings_is_listed_and_chosen_only_after_apply() {
    let (home, gateway, found) = started("s20_22_a_profile_staged_with_the_whole_settings");
    assert_eq!(get(&found, "/admin/status")["profile"], json!("work"));
    assert_eq!(saved(&found), json!("work"));
    // New profile, as the screen stages it: the list read, one entry added at the end.
    let mut edited = config(&found);
    edited["profile"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "writing", "models": ["coder", "chat"]}));
    let answer = stage(&found, &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let pending = get(&found, "/admin/config-pending");
    assert_eq!(pending["pending"], true);
    assert_eq!(
        pending["config"]["profile"][2],
        json!({"name": "writing", "models": ["coder", "chat"]})
    );
    // Not in effect yet: not listed, and Activate would be refused (#30).
    assert_eq!(
        get(&found, "/admin/profiles"),
        json!({"profiles": ["work", "evening"]})
    );
    let refused = switch(&found, "writing");
    assert_eq!(refusal(&refused).0, 404);
    assert_eq!(refusal(&refused).1, "profile_not_found");
    assert_eq!(saved(&found), json!("work"), "the selection is kept");
    // Applied: listed, its models in order, and it can be chosen for the next start.
    apply(&found);
    assert_eq!(
        get(&found, "/admin/profiles"),
        json!({"profiles": ["work", "evening", "writing"]})
    );
    assert_eq!(
        config(&found)["profile"][2]["models"],
        json!(["coder", "chat"])
    );
    let answer = switch(&found, "writing");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap(),
        json!({"profile": "writing", "restart_required": true})
    );
    assert_eq!(saved(&found), json!("writing"), "Starts next time");
    assert_eq!(
        get(&found, "/admin/status")["profile"],
        json!("work"),
        "Active until the restart"
    );
    // The running one again needs no restart.
    assert_eq!(
        switch(&found, "work").json().unwrap(),
        json!({"profile": "work", "restart_required": false})
    );
    finish(home, gateway);
}

#[test]
fn s20_22_c12_2_renaming_the_saved_profile_keeps_the_selection_and_null_removes_every_profile() {
    let (home, gateway, found) = started("s20_22_renaming_the_saved_profile");
    // Renamed in its place, as the screen's Edit does.
    let mut edited = config(&found);
    edited["profile"][0]["name"] = json!("everyday");
    let answer = stage(&found, &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    apply(&found);
    assert_eq!(
        get(&found, "/admin/profiles"),
        json!({"profiles": ["everyday", "evening"]})
    );
    // The selection still names the old one, now gone: the screen warns.
    assert_eq!(saved(&found), json!("work"));
    // The last profiles removed: the list is left out of the settings.
    let mut edited = config(&found);
    edited["profile"] = Value::Null;
    let answer = stage(&found, &edited);
    assert_eq!(answer.status, 200, "{}", answer.text());
    apply(&found);
    assert_eq!(get(&found, "/admin/profiles"), json!({"profiles": []}));
    assert!(
        config(&found).get("profile").is_none(),
        "{}",
        config(&found)
    );
    let text = fs::read_to_string(settings_path(&home)).unwrap();
    assert!(!text.contains("[[profile]]"), "{text}");
    finish(home, gateway);
}
