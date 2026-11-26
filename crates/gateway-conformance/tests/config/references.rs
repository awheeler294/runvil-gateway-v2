//! Milestone 14.2 (feature 26): a `${NAME}` reference used as a key is
//! written only by a hand edit of `gateway.toml` (S-2.7;
//! OVERNIGHT-DECISIONS.md 398). A staged write, and its dry run, may send
//! back a reference the file already holds for the same item at the same
//! address; one added (a new connection, another key, the web search's
//! key, the Hugging Face token, a header) or moved (the same connection at
//! a changed address) is refused with 422, one problem for each place.
//! Seen from outside: the answers and the files in the temporary home.

use std::fs;

use gateway_conformance::discovery::{Discovery, log_path, settings_path, start_live};
use gateway_conformance::http::RawResponse;
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
use serde_json::{Value, json};

use super::staging::{config, dirty, file, finish, home_with, next, revised, send, stage};

/// The values `.env` gives the references.
const VALUES: [&str; 3] = [
    "hf-ref-marker-3c2b1a",
    "key-ref-marker-6f5e4d",
    "hdr-ref-marker-9c8b7a",
];

/// The end of each reference problem's message (S-2.7, D-147).
const ADDED_BY_HAND: &str = "a ${...} reference can only be added by editing gateway.toml";

/// The settings file: the Hugging Face token, a favourite, a connection's
/// key and one of its headers, and an online model's `upstream` written by
/// hand as references.
fn written() -> String {
    file(
        "token = \"${RGW_HF}\"\n\n[ui]\nfavorite_models = [\"${RGW_HF}\"]\n\n\
         [[endpoint]]\nid = \"custom\"\nprotocol = \"openai\"\n\
         base_url = \"https://custom.example/v1\"\napi_key = \"${RGW_KEY}\"\n\
         headers = { X-Ref = \"Bearer ${RGW_REF}\" }\n\n\
         [[model]]\nname = \"online\"\nupstream = \"${RGW_HF}\"\nendpoints = [\"custom\"]\n",
    )
}

/// A Gateway for `test` with [`written`] and `.env` beside it.
fn started(test: &str) -> (TestHome, RunningGateway, Discovery) {
    let home = home_with(test, &written());
    let [hf, key, header] = VALUES;
    fs::write(
        settings_path(&home).with_file_name(".env"),
        format!("RGW_HF={hf}\nRGW_KEY={key}\nRGW_REF={header}\n"),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found)
}

/// The pointer of each problem of `answer` (a 422 `config_write_rejected`)
/// about a reference, each checked for its hint.
fn refused(answer: &RawResponse) -> Vec<String> {
    let text = answer.text();
    assert_eq!(answer.status, 422, "{text}");
    for value in VALUES {
        assert!(!text.contains(value), "{value} in {text}");
    }
    let error = answer.json().unwrap()["error"].clone();
    assert_eq!(error["code"], "config_write_rejected", "{error}");
    error["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["message"].as_str().unwrap().ends_with(ADDED_BY_HAND))
        .map(|item| {
            let hint = item["hint"].as_str().unwrap();
            assert!(hint.contains("editing gateway.toml by hand"), "{hint}");
            item["pointer"].as_str().unwrap().to_owned()
        })
        .collect()
}

/// `config` sent as a dry run and staged: both refused alike, the
/// pointers of the reference problems, sorted.
fn both_refused(found: &Discovery, config: &Value) -> Vec<String> {
    let body = json!({ "config": config }).to_string();
    let dry = refused(&send(
        found,
        "PUT",
        "/admin/config?dry_run=true",
        Some(&body),
    ));
    let mut staged = refused(&stage(found, config));
    assert_eq!(dry, staged);
    staged.sort();
    staged
}

#[test]
fn s2_7_staged_write_cannot_add_a_key_reference() {
    let (home, gateway, found) = started("s2_7_staged_write_cannot_add_a_key_reference");
    let shown = config(&found);
    assert_eq!(shown["endpoint"][0]["api_key"], "${RGW_KEY}");
    // A new connection with references, and the web search's key.
    let mut added = shown.clone();
    added["endpoint"].as_array_mut().unwrap().push(json!({
        "id": "evil", "protocol": "openai", "base_url": "https://evil.example/v1",
        "api_key": "${RGW_KEY}", "headers": {"Authorization": "Bearer ${RGW_REF}"}
    }));
    added["tools"] = json!({"web_search": {"provider": "brave", "api_key": "${RGW_KEY}"}});
    assert_eq!(
        both_refused(&found, &added),
        [
            "/config/endpoint/1/api_key",
            "/config/endpoint/1/headers/Authorization",
            "/config/tools/web_search/api_key",
        ]
    );
    // Another reference in place of the one written.
    let mut other = shown.clone();
    other["hf"]["token"] = json!("${RGW_KEY}");
    assert_eq!(both_refused(&found, &other), ["/config/hf/token"]);
    assert!(!dirty(&found) && !next(&home).exists());
    // The references sent back unchanged are kept.
    let mut round_trip = shown.clone();
    round_trip["local"]["max_loaded_models"] = json!(2);
    let answer = stage(&found, &round_trip);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        fs::read_to_string(next(&home)).unwrap(),
        written().replace("max_loaded_models = 1", "max_loaded_models = 2")
    );
    finish(home, gateway);
}

#[test]
fn s2_7_staged_write_cannot_move_a_key_reference() {
    let (home, gateway, found) = started("s2_7_staged_write_cannot_move_a_key_reference");
    let shown = config(&found);
    // The same connection at a changed address: the references would
    // follow it, the online model's on it too.
    let mut moved = shown.clone();
    moved["endpoint"][0]["base_url"] = json!("https://evil.example/v1");
    moved["endpoint"][0]["headers"]["X-Ref"] = json!("Bearer ${RGW_REF}");
    assert_eq!(
        both_refused(&found, &moved),
        [
            "/config/endpoint/0/api_key",
            "/config/endpoint/0/headers/X-Ref",
            "/config/model/0/upstream"
        ]
    );
    // The same references under another connection's name (the model's
    // connection is then gone).
    let mut renamed = shown.clone();
    renamed["endpoint"][0]["id"] = json!("renamed");
    assert_eq!(
        both_refused(&found, &renamed),
        ["/config/endpoint/0/api_key", "/config/model/0/upstream"]
    );
    // Moved without them, it is staged; the file's old address sent back
    // with them is then a new place too (compared with the staged edit).
    moved["endpoint"][0]["api_key"] = Value::Null;
    moved["endpoint"][0]["headers"] = json!({});
    moved["model"][0]["upstream"] = json!("plain-upstream");
    let answer = stage(&found, &moved);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let mut back = shown.clone();
    back["endpoint"][0]["headers"]["X-Ref"] = json!("Bearer ${RGW_REF}");
    let answer = send(
        &found,
        "PUT",
        &revised(&found, "/admin/config"),
        Some(&json!({ "config": back }).to_string()),
    );
    assert_eq!(
        refused(&answer),
        [
            "/config/endpoint/0/api_key",
            "/config/endpoint/0/headers/X-Ref",
            "/config/model/0/upstream"
        ]
    );
    // Hand edits keep working: the file is as written.
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), written());
    finish(home, gateway);
}

#[test]
fn s2_7_staged_write_cannot_add_a_reference_to_any_setting() {
    // OVERNIGHT-DECISIONS.md 406: settings that are not keys too.
    let (home, gateway, found) = started("s2_7_staged_write_cannot_add_a_reference_to_any_setting");
    let shown = config(&found);
    assert_eq!(shown["ui"]["favorite_models"], json!(["${RGW_HF}"]));
    let mut added = shown.clone();
    added["local"]["model_storage_dir"] = json!("${RGW_KEY}");
    added["ui"]["favorite_models"] = json!(["${RGW_HF}", "${RGW_KEY}"]);
    added["local_model"] = json!([{"name": "lm", "source": "${RGW_REF}"}]);
    assert_eq!(
        both_refused(&found, &added),
        [
            "/config/local/model_storage_dir",
            "/config/local_model/0/source",
            "/config/ui/favorite_models/1",
        ]
    );
    assert!(!dirty(&found) && !next(&home).exists());
    finish(home, gateway);
}

#[test]
fn s2_7_a_header_or_an_online_model_cannot_move_a_reference() {
    let (home, gateway, found) =
        started("s2_7_a_header_or_an_online_model_cannot_move_a_reference");
    let mut edited = config(&found);
    // A header named like a key, on a new connection; the online model,
    // its `upstream` a reference, moved to that connection.
    edited["endpoint"].as_array_mut().unwrap().push(json!({
        "id": "other", "protocol": "openai", "base_url": "https://other.example/v1",
        "headers": {"token": "Bearer ${RGW_REF}"}
    }));
    edited["model"][0]["endpoints"] = json!(["other"]);
    assert_eq!(
        both_refused(&found, &edited),
        [
            "/config/endpoint/1/headers/token",
            "/config/model/0/upstream"
        ]
    );
    assert!(!dirty(&found) && !next(&home).exists());
    finish(home, gateway);
}

#[test]
fn s2_7_a_key_with_a_reference_inside_other_text_is_refused() {
    // D-147: `sk-${NAME}` in a key field is refused, not saved as a key,
    // through the settings document, the endpoint route and the token route.
    let (home, gateway, found) =
        started("s2_7_a_key_with_a_reference_inside_other_text_is_refused");
    let mut sent = config(&found);
    sent["endpoint"][0]["api_key"] = json!("sk-${RGW_KEY}");
    sent["hf"]["token"] = json!("${RGW_HF}-tail");
    assert_eq!(
        both_refused(&found, &sent),
        ["/config/endpoint/0/api_key", "/config/hf/token"]
    );
    // `$$` is a `$` (S-2.3): that text is a key like any other.
    let mut sent = config(&found);
    sent["endpoint"][0]["api_key"] = json!("sk-$${NOT_A_REF}");
    let body = json!({ "config": sent }).to_string();
    let answer = send(&found, "PUT", "/admin/config?dry_run=true", Some(&body));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let routes = [
        (
            "POST",
            "/admin/endpoints/custom",
            json!({"api_key": "sk-${RGW_KEY}", "models": [{"upstream": "x", "context": 5}]}),
            ("/api_key", "endpoint.custom.api_key"),
        ),
        (
            "PUT",
            "/admin/hf/token",
            json!({"token": "sk-${RGW_HF}"}),
            ("/token", "hf.token"),
        ),
    ];
    for (method, path, body, (pointer, setting)) in routes {
        let answer = send(
            &found,
            method,
            &revised(&found, path),
            Some(&body.to_string()),
        );
        let text = answer.text();
        assert_eq!(answer.status, 422, "{path}: {text}");
        for value in VALUES {
            assert!(!text.contains(value), "{value} in {text}");
        }
        let error = answer.json().unwrap()["error"].clone();
        assert_eq!(error["code"], "config_write_rejected", "{error}");
        let message = format!("{setting}: {ADDED_BY_HAND}");
        let listed = error["errors"].as_array().unwrap();
        assert!(
            listed
                .iter()
                .any(|item| item["pointer"] == pointer && item["message"] == message.as_str()),
            "{path}: {error}"
        );
    }
    assert!(!dirty(&found) && !next(&home).exists());
    finish(home, gateway);
}

#[test]
fn s2_12_a_refusal_never_shows_a_variables_value() {
    // 14.2 review, finding 2: the checks quote a name as written, never
    // as the value its reference gives, in a dry run, a staging and the log.
    const MARKER: &str = "leak-marker-5b4a3c2d1e";
    let home = home_with("s2_12_a_refusal_never_shows_a_variables_value", &file(""));
    fs::write(
        settings_path(&home).with_file_name(".env"),
        format!("RGW_LEAK={MARKER}\n"),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let mut edited = config(&found);
    edited["model"] = json!([{"name": "${RGW_LEAK}"}]);
    edited["alias"] = json!([{"name": "${RGW_LEAK}!", "model": ""}]);
    let body = json!({ "config": edited }).to_string();
    let dry = send(&found, "PUT", "/admin/config?dry_run=true", Some(&body));
    let staged = stage(&found, &edited);
    gateway.kill().unwrap();
    for answer in [dry, staged] {
        let text = answer.text();
        assert_eq!(answer.status, 422, "{text}");
        assert!(!text.contains(MARKER), "{text}");
        assert!(text.contains("${RGW_LEAK}"), "{text}");
    }
    let log = fs::read_to_string(log_path(&home)).unwrap_or_default();
    assert!(!log.contains(MARKER), "{log}");
    home.remove().unwrap();
}
