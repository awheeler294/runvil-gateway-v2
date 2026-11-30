//! Milestone 20.11 (feature 37, for 32): the live transcription model
//! entry routes, `/admin/stt-models` (E-1.13), with the rules every
//! resource route shares (E-1.6): reads with the revision and how each
//! entry differs from what runs, writes staged on top of the staged edit
//! through the same checks as `PUT /admin/config` (S-23.3's among them),
//! 409 and 404, and a removal taking the entry out of every profile.
//! Changes take effect at the next start (S-2.9). The cross-site check
//! covers these routes in `security.rs` (S-3.18).

use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::RawResponse;
use gateway_conformance::{GatewayCommand, RunningGateway, TestHome, select_profile};
use serde_json::{Value, json};

use super::aliases::{at_revision, pointers};
use super::revisions::revised;
use super::staging::{dirty, file, finish, get, home_with, next, refusal, send};

/// The settings file: a local model, an interim and a final speech model,
/// profile `talk` naming both and profile `quiet` naming neither.
fn written() -> String {
    file(
        "\n[[local_model]]\nname = \"chat\"\nsource = \"acme/Chat-GGUF:Q4_K_M\"\n\n\
         [[stt_model]]\nname = \"ears\"\nrole = \"interim\"\nsource = \"https://h.example/ears.bin\"\n\n\
         [[stt_model]]\nname = \"ears-final\"\nrole = \"final\"\nsource = \"https://h.example/final.bin\"\n\n\
         [[profile]]\nname = \"talk\"\nmodels = [\"chat\", \"ears\", \"ears-final\"]\n\n\
         [[profile]]\nname = \"quiet\"\nmodels = []\n",
    )
}

/// A Gateway for `test` with [`written`], started on profile `quiet`, so
/// no speech model loads.
fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
    let home = home_with(test, &written());
    select_profile(&settings_path(&home), "quiet").unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found)
}

/// `method /admin/stt-models` at the revision now, `query` after it.
fn write(found: &Discovery, method: &str, query: &str, body: Option<&Value>) -> RawResponse {
    at_revision(found, method, "/admin/stt-models", query, body)
}

/// The names and `pending` of `GET /admin/stt-models`' entries.
fn listed(found: &Discovery) -> Vec<(String, Value)> {
    get(found, "/admin/stt-models")["stt_models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let name = entry["name"].as_str().unwrap().to_owned();
            (name, entry["pending"].clone())
        })
        .collect()
}

#[test]
fn e1_13_e1_1_the_entries_and_one_entry_are_read_with_the_revision() {
    let (home, gateway, found) = start("e1_13_e1_1_the_entries_and_one_entry");
    let answer = send(&found, "GET", "/admin/stt-models", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(
        body["stt_models"][0],
        json!({"name": "ears", "role": "interim", "source": "https://h.example/ears.bin",
               "pending": null})
    );
    assert_eq!(
        listed(&found),
        [
            ("ears".to_owned(), Value::Null),
            ("ears-final".to_owned(), Value::Null)
        ]
    );
    let one = get(&found, "/admin/stt-models?name=ears-final");
    assert_eq!(one["revision"], revision);
    assert_eq!(one["stt_model"]["pending"], Value::Null);
    assert_eq!(
        one["running"],
        json!({"name": "ears-final", "role": "final", "source": "https://h.example/final.bin"})
    );
    // No such entry, and a local model's name.
    for name in ["nope", "chat"] {
        let answer = send(
            &found,
            "GET",
            &format!("/admin/stt-models?name={name}"),
            None,
        );
        let (status, code, message) = refusal(&answer);
        assert_eq!((status, code.as_str()), (404, "stt_model_not_found"));
        assert_eq!(
            answer.json().unwrap()["error"]["type"],
            "invalid_request_error"
        );
        assert!(message.contains(name), "{message}");
        assert_eq!(pointers(&answer), [""]);
    }
    finish(home, gateway);
}

#[test]
fn e1_13_e1_2_e1_4_e1_6_a_post_stages_a_new_entry_and_refuses_a_name_in_use() {
    let (home, gateway, found) = start("e1_13_e1_2_e1_4_e1_6_a_post_stages");
    let entry = json!({"name": "ears-2", "role": "final", "source": "D:/speech/e2.bin"});
    // The revision is needed and must be the current one; a dry run needs
    // none, stages nothing and says the change waits for a restart.
    let sent = entry.to_string();
    let answer = send(&found, "POST", "/admin/stt-models", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = send(
        &found,
        "POST",
        "/admin/stt-models?revision=old-1",
        Some(&sent),
    );
    assert_eq!(refusal(&answer).1, "config_revision_stale");
    let answer = send(
        &found,
        "POST",
        "/admin/stt-models?dry_run=true",
        Some(&sent),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let run = answer.json().unwrap();
    assert_eq!(run["dry_run"], true);
    assert_eq!(run["changes"][0]["path"], "stt_model.ears-2");
    assert_eq!(run["restart_required"], true);
    assert!(!dirty(&found));
    let answer = write(&found, "POST", "", Some(&entry));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["revision"],
        get(&found, "/admin/config-dirty")["revision"]
    );
    let mut expected = entry.clone();
    expected["pending"] = json!("added");
    assert_eq!(body["stt_model"], expected);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.starts_with("# The owner's comment."), "{staged}");
    assert!(staged.contains("name = \"ears-2\""), "{staged}");
    // A name any model entry has, staged or written, is 409.
    for name in ["ears-2", "ears", "chat"] {
        let sent = json!({"name": name, "role": "interim", "source": "D:/x.bin"});
        let answer = write(&found, "POST", "", Some(&sent));
        let (status, code, _) = refusal(&answer);
        assert_eq!((status, code.as_str()), (409, "stt_model_exists"), "{name}");
        assert_eq!(
            answer.json().unwrap()["error"]["type"],
            "invalid_request_error"
        );
    }
    // S-23.3's checks, pointing into the body sent (E-1.5).
    let sent = json!({"name": "x", "role": "loud", "source": "D:/x.bin"});
    let answer = write(&found, "POST", "", Some(&sent));
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert!(
        message.contains("stt_model \"x\".role must be interim or final"),
        "{message}"
    );
    // (The settings checks also say the bad role is missing.)
    let pointed = pointers(&answer);
    assert!(
        pointed.iter().all(|pointer| pointer == "/role"),
        "{pointed:?}"
    );
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    finish(home, gateway);
}

#[test]
fn e1_13_e1_6_put_and_patch_change_one_entry_never_renaming_it() {
    let (home, gateway, found) = start("e1_13_e1_6_put_and_patch_change_one_entry");
    let sent = json!({"role": "final", "source": "D:/speech/final.bin"});
    let answer = write(&found, "PUT", "name=ears-final", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["stt_model"],
        json!({"name": "ears-final", "role": "final", "source": "D:/speech/final.bin",
               "pending": "changed"})
    );
    // A PATCH on top of the staged edit.
    let pin = "AB".repeat(32);
    let answer = write(&found, "PATCH", "name=ears", Some(&json!({"sha256": pin})));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["stt_model"]["sha256"], pin);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("D:/speech/final.bin"), "{staged}");
    let one = get(&found, "/admin/stt-models?name=ears");
    assert_eq!(one["stt_model"]["pending"], "changed");
    assert!(one["running"].get("sha256").is_none());
    // Renaming, no ?name=, no such entry, and a bad value.
    let answer = write(
        &found,
        "PUT",
        "name=ears",
        Some(&json!({"name": "other", "role": "interim", "source": "D:/x.bin"})),
    );
    assert_eq!(refusal(&answer).1, "malformed_request");
    assert_eq!(pointers(&answer), ["/name"]);
    let answer = write(&found, "PATCH", "", Some(&json!({"role": "final"})));
    assert_eq!(refusal(&answer).1, "malformed_request");
    for method in ["PUT", "PATCH", "DELETE"] {
        let body = (method != "DELETE").then(|| json!({"role": "final"}));
        let answer = write(&found, method, "name=chat", body.as_ref());
        assert_eq!(refusal(&answer).1, "stt_model_not_found", "{method}");
    }
    let answer = write(&found, "PATCH", "name=ears", Some(&json!({"sha256": "12"})));
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/sha256"]);
    finish(home, gateway);
}

#[test]
fn e1_13_s2_9_a_delete_removes_the_entry_from_every_profile_at_the_next_start() {
    let (home, gateway, found) = start("e1_13_s2_9_a_delete_removes_the_entry");
    let answer = write(&found, "DELETE", "name=ears-final&dry_run=true", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!dirty(&found));
    let answer = write(&found, "DELETE", "name=ears-final", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(
        body["removed"],
        json!({"stt_model": "ears-final", "profiles": ["talk"]})
    );
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("ears-final"), "{staged}");
    assert!(staged.contains("models = [\"chat\", \"ears\"]"), "{staged}");
    // Still listed, last, as removed; still read by name; writes are 404.
    assert_eq!(
        listed(&found),
        [
            ("ears".to_owned(), Value::Null),
            ("ears-final".to_owned(), json!("removed"))
        ]
    );
    assert_eq!(
        get(&found, "/admin/stt-models?name=ears-final")["running"]["name"],
        "ears-final"
    );
    let answer = write(&found, "DELETE", "name=ears-final", None);
    assert_eq!(refusal(&answer).1, "stt_model_not_found");
    assert_eq!(fs::read_to_string(settings_path(&home)).unwrap(), written());
    // The apply writes it, and it takes effect at the next start.
    let answer = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["restart_required"], true);
    assert!(
        !fs::read_to_string(settings_path(&home))
            .unwrap()
            .contains("ears-final")
    );
    finish(home, gateway);
}

/// Issue: https://github.com/cppalliance/runvil-gateway/issues/29 (R-93).
#[test]
fn e1_13_s23_3_removing_the_interim_model_a_final_needs_is_refused_in_plain_words() {
    let (home, gateway, found) = start("e1_13_s23_3_removing_the_interim_model");
    let answer = write(&found, "DELETE", "name=ears", None);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let body = answer.json().unwrap();
    let plain = "profile \"talk\" names the final speech model ears-final without an interim one; add one interim speech model or remove the final one";
    assert_eq!(answer.status, 422, "{body}");
    assert_eq!(body["error"]["type"], "invalid_request_error");
    assert_eq!(body["error"]["code"], "config_write_rejected");
    // S-2.4's joined message ends with it; the one problem is exactly it,
    // about the request as a whole (a removal sends no entry).
    let joined = body["error"]["message"].as_str().unwrap();
    assert!(
        joined.ends_with(&format!("1 problem(s): {plain}")),
        "{body}"
    );
    assert_eq!(
        body["error"]["errors"],
        json!([{"pointer": "", "message": plain, "hint": null}]),
        "{body}"
    );
    assert!(!dirty(&found));
    // Removing the final one first, then the interim one, works.
    let answer = write(&found, "DELETE", "name=ears-final", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = write(&found, "DELETE", "name=ears", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["removed"],
        json!({"stt_model": "ears", "profiles": ["talk"]})
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("models = [\"chat\"]"), "{staged}");
    finish(home, gateway);
}
