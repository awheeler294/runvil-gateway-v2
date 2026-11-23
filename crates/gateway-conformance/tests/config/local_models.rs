//! Milestone 14.5 (feature 37a, part 37a-f): the local model entry routes,
//! `/admin/local-models` (E-1.8), with the rules every resource route
//! shares (E-1.6): reads with the revision and how each entry differs
//! from what runs, writes staged on top of the staged edit through the
//! same checks as `PUT /admin/config`, 409 and 404, a model found on disk
//! given S-2.7's defaults, and a removal taking the name out of profiles
//! and aliases. Seen from outside: the answers and the files in the
//! temporary home.

use std::fs;

use gateway_conformance::TestHome;
use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{RawResponse, request};
use serde_json::{Value, json};

use super::revisions::revised;
use super::staging::{dirty, file, finish, get, next, refusal, send, start};

/// A model's `env` value written in the file: a key (decision 397).
const ENV: &str = "local-model-env-marker-0451";

/// The settings file: two local models, two aliases and a profile.
fn written() -> String {
    file(&format!(
        "\n[[local_model]]\nname = \"chat\"\nsource = \"acme/Chat-GGUF:Q4_K_M\"\ncontext = 8192\n\
         env = {{ RGW_MODEL_VAR = \"{ENV}\" }}\n\n\
         [[local_model]]\nname = \"coder\"\nsource = \"acme/Coder-GGUF:Q4_K_M\"\n\n\
         [[alias]]\nname = \"talk\"\nmodel = \"chat\"\n\n\
         [[alias]]\nname = \"write\"\nmodel = \"coder\"\n\n\
         [[profile]]\nname = \"work\"\nmodels = [\"chat\", \"coder\"]\n"
    ))
}

/// `method /admin/local-models` (with `query` after `?`, the revision
/// added) and `body`.
fn write(found: &Discovery, method: &str, query: &str, body: Option<&Value>) -> RawResponse {
    let path = revised(found, "/admin/local-models");
    let path = if query.is_empty() {
        path
    } else {
        format!("{path}&{query}")
    };
    let body = body.map(Value::to_string);
    send(found, method, &path, body.as_deref())
}

/// The names and `pending` of `GET /admin/local-models`' entries.
fn listed(found: &Discovery) -> Vec<(String, Value)> {
    get(found, "/admin/local-models")["local_models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let name = entry["name"].as_str().unwrap().to_owned();
            (name, entry["pending"].clone())
        })
        .collect()
}

/// The pointers of a refusal's list (E-1.5).
fn pointers(answer: &RawResponse) -> Vec<String> {
    answer.json().unwrap()["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["pointer"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn e1_8_e1_1_the_entries_and_one_entry_are_read_with_the_revision() {
    let (home, gateway, found) = start("e1_8_e1_1_the_entries_and_one_entry", &written());
    let answer = send(&found, "GET", "/admin/local-models", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(
        body["local_models"][0],
        json!({"name": "chat", "source": "acme/Chat-GGUF:Q4_K_M", "context": 8192,
               "env": {"RGW_MODEL_VAR": "***"}, "pending": null})
    );
    assert_eq!(
        listed(&found),
        [
            ("chat".to_owned(), Value::Null),
            ("coder".to_owned(), Value::Null)
        ]
    );
    let one = get(&found, "/admin/local-models?name=coder");
    assert_eq!(one["revision"], revision);
    assert_eq!(one["local_model"]["source"], "acme/Coder-GGUF:Q4_K_M");
    assert_eq!(one["local_model"]["pending"], Value::Null);
    assert_eq!(
        one["running"],
        json!({"name": "coder", "source": "acme/Coder-GGUF:Q4_K_M"})
    );
    assert!(!answer.text().contains(ENV));
    assert!(
        !get(&found, "/admin/local-models?name=chat")
            .to_string()
            .contains(ENV)
    );
    // No such entry: 404, with the list of problems.
    let answer = send(&found, "GET", "/admin/local-models?name=talk", None);
    let (status, code, message) = refusal(&answer);
    assert_eq!((status, code.as_str()), (404, "local_model_not_found"));
    assert!(message.contains("talk"), "{message}");
    assert_eq!(pointers(&answer), [""]);
    finish(home, gateway);
}

#[test]
fn e1_8_e1_6_a_post_stages_a_new_entry_and_refuses_a_name_in_use() {
    let (home, gateway, found) = start("e1_8_e1_6_a_post_stages_a_new_entry", &written());
    let entry = json!({"name": "fresh", "source": "acme/Fresh-GGUF:Q8_0", "context": 4096});
    // The revision is needed; a dry run needs none and stages nothing.
    let sent = entry.to_string();
    let answer = send(&found, "POST", "/admin/local-models", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let path = "/admin/local-models?dry_run=true";
    let answer = send(&found, "POST", path, Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["changes"][0]["path"],
        "local_model.fresh"
    );
    assert!(!dirty(&found));
    // `?name=` is not taken by a POST.
    let answer = write(&found, "POST", "name=fresh", Some(&entry));
    assert_eq!(refusal(&answer).1, "malformed_request");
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
    assert_eq!(body["local_model"], expected);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.starts_with("# The owner's comment."), "{staged}");
    assert!(staged.contains("name = \"fresh\""), "{staged}");
    assert!(staged.contains(ENV), "the other entries are kept: {staged}");
    assert_eq!(
        listed(&found),
        [
            ("chat".to_owned(), Value::Null),
            ("coder".to_owned(), Value::Null),
            ("fresh".to_owned(), json!("added"))
        ]
    );
    // A name in use, staged or written, is 409; nothing more is staged.
    for name in ["fresh", "chat"] {
        let answer = write(
            &found,
            "POST",
            "",
            Some(&json!({"name": name, "source": "a/b:Q4"})),
        );
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (409, "local_model_exists"),
            "{name}"
        );
        assert_eq!(
            answer.json().unwrap()["error"]["type"],
            "invalid_request_error"
        );
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    // A refused entry points into the body sent.
    let answer = write(
        &found,
        "POST",
        "",
        Some(&json!({"name": "bad", "source": "a/b:Q4", "context": "big"})),
    );
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/context"]);
    finish(home, gateway);
}

/// The test home's models folder, made.
fn models_dir(home: &TestHome) -> std::path::PathBuf {
    let models = home.home().join(".runvil").join("models");
    fs::create_dir_all(&models).unwrap();
    models
}

#[test]
fn e1_8_s2_7_a_model_found_on_disk_gets_the_three_defaults_and_its_source() {
    let (home, gateway, found) = start("e1_8_s2_7_a_model_found_on_disk", &file(""));
    let models = models_dir(&home);
    let deep = models.join("mine").join("deeper").join("Deep-Q4_K_M.gguf");
    fs::create_dir_all(deep.parent().unwrap()).unwrap();
    fs::write(&deep, b"deep").unwrap();
    let hand = models.join("Hand-Q8_0.gguf");
    fs::write(&hand, b"hand").unwrap();
    let hand = hand.to_string_lossy().into_owned();
    let sent = json!({"name": "mine/deeper:Q4_K_M", "default_temperature": 0.3});
    let answer = write(&found, "POST", "", Some(&sent));
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["local_model"],
        json!({"name": "mine/deeper:Q4_K_M", "default_temperature": 0.3,
               "source": "mine/deeper:Q4_K_M", "context": 32768,
               "cache_type_k": "q8_0", "cache_type_v": "q8_0", "pending": "added"})
    );
    // A file named by its path: its path is its source; what is sent wins.
    let sent = json!({"name": hand, "context": 2048});
    let answer = write(&found, "POST", "", Some(&sent));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let entry = &answer.json().unwrap()["local_model"];
    assert_eq!(entry["source"], hand.as_str());
    assert_eq!(entry["context"], 2048);
    assert_eq!(entry["cache_type_v"], "q8_0");
    // Not found on disk: nothing added, so a missing source is refused.
    let answer = write(&found, "POST", "", Some(&json!({"name": "Hand-Q8_0"})));
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/source"]);
    finish(home, gateway);
}

#[test]
fn e1_8_e1_6_put_and_patch_change_one_entry_never_renaming_it() {
    let (home, gateway, found) = start("e1_8_e1_6_put_and_patch_change_one_entry", &written());
    // A PUT leaving out env keeps it (only a hand edit changes it).
    let sent = json!({"source": "acme/Chat-GGUF:Q8_0"});
    let answer = write(&found, "PUT", "name=chat", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["local_model"],
        json!({"name": "chat", "source": "acme/Chat-GGUF:Q8_0",
               "env": {"RGW_MODEL_VAR": "***"}, "pending": "changed"})
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains(ENV), "{staged}");
    assert!(!staged.contains("context = 8192"), "{staged}");
    // A PATCH on top of the staged edit.
    let answer = write(
        &found,
        "PATCH",
        "name=coder",
        Some(&json!({"context": 4096})),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["local_model"]["context"], 4096);
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(
        staged.contains("Q8_0"),
        "on top of the staged edit: {staged}"
    );
    let one = get(&found, "/admin/local-models?name=coder");
    assert_eq!(one["local_model"]["pending"], "changed");
    assert!(one["running"].get("context").is_none());
    // Renaming, no ?name=, no such entry, and a bad value.
    let answer = write(
        &found,
        "PUT",
        "name=chat",
        Some(&json!({"name": "other", "source": "a/b:Q4"})),
    );
    assert_eq!(refusal(&answer).1, "malformed_request");
    assert_eq!(pointers(&answer), ["/name"]);
    let answer = write(&found, "PATCH", "", Some(&json!({"context": 1})));
    assert_eq!(refusal(&answer).1, "malformed_request");
    for method in ["PUT", "PATCH"] {
        let answer = write(
            &found,
            method,
            "name=talk",
            Some(&json!({"source": "a/b:Q4"})),
        );
        assert_eq!(refusal(&answer).1, "local_model_not_found", "{method}");
    }
    let answer = write(
        &found,
        "PATCH",
        "name=coder",
        Some(&json!({"gpu_layers": "many"})),
    );
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/gpu_layers"]);
    // Changing env is refused: only a hand edit changes it (S-2.11).
    let answer = write(&found, "PATCH", "name=chat", Some(&json!({"env": null})));
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert!(!answer.text().contains(ENV));
    finish(home, gateway);
}

#[test]
fn e1_8_s9_12_a_delete_takes_the_name_out_of_profiles_and_aliases() {
    let (home, gateway, found) = start("e1_8_s9_12_a_delete_takes_the_name_out", &written());
    let answer = write(&found, "DELETE", "name=chat&dry_run=true", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!dirty(&found));
    let answer = write(&found, "DELETE", "name=chat", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(
        body["removed"],
        json!({"local_model": "chat", "profiles": ["work"], "aliases": ["talk"]})
    );
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert!(body["revision"].is_string());
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("name = \"chat\""), "{staged}");
    assert!(!staged.contains("talk"), "{staged}");
    assert!(staged.contains("models = [\"coder\"]"), "{staged}");
    // Still listed, last, as removed; still read by name; writes are 404.
    assert_eq!(
        listed(&found),
        [
            ("coder".to_owned(), Value::Null),
            ("chat".to_owned(), json!("removed"))
        ]
    );
    let one = get(&found, "/admin/local-models?name=chat");
    assert_eq!(one["local_model"]["pending"], "removed");
    assert_eq!(one["running"]["name"], "chat");
    for method in ["DELETE", "PATCH"] {
        let body = (method == "PATCH").then(|| json!({"context": 1}));
        let answer = write(&found, method, "name=chat", body.as_ref());
        assert_eq!(refusal(&answer).1, "local_model_not_found", "{method}");
    }
    // The change log has the removal; the file on disk is untouched.
    let log = request(found.port, "GET", "/admin/config-log", &[&found.bearer()]).unwrap();
    assert_eq!(log.json().unwrap()["entries"][0]["action"], "stage");
    assert_eq!(
        fs::read_to_string(gateway_conformance::discovery::settings_path(&home)).unwrap(),
        written()
    );
    finish(home, gateway);
}

#[test]
fn e1_8_e1_5_a_hand_written_local_model_table_is_refused_never_dropped() {
    let (home, gateway, found) = start("e1_8_e1_5_a_hand_written_local_model_table", &file(""));
    // A hand edit after start: one `[local_model]` table, not a list.
    let settings = gateway_conformance::discovery::settings_path(&home);
    let hand = format!(
        "{}\n[local_model]\nname = \"x\"\nsource = \"a/b:Q4\"\n",
        file("")
    );
    fs::write(&settings, &hand).unwrap();
    let sent = json!({"name": "new", "source": "acme/New-GGUF:Q4_K_M"});
    let answer = write(&found, "POST", "", Some(&sent));
    let (status, code, message) = refusal(&answer);
    assert_eq!(
        (status, code.as_str()),
        (422, "config_write_rejected"),
        "{message}"
    );
    assert!(message.contains("[[local_model]]"), "{message}");
    assert_eq!(pointers(&answer), [""]);
    let answer = write(&found, "DELETE", "name=x", None);
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert!(!dirty(&found));
    assert_eq!(fs::read_to_string(&settings).unwrap(), hand);
    finish(home, gateway);
}
