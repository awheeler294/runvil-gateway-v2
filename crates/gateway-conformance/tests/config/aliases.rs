//! Milestone 14.6 (feature 37a, part 37a-g): the alias routes,
//! `/admin/aliases` and `/admin/aliases/{name}` (E-1.11), with the rules
//! every resource route shares (E-1.6): reads with the revision and how
//! each alias differs from what runs, writes staged on top of the staged
//! edit through the same checks as `PUT /admin/config` (S-9.12's among
//! them), 409 and 404, no renaming, and a hand-written table refused.
//! Seen from outside: the answers and the files in the temporary home.

use std::fs;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::RawResponse;
use serde_json::{Value, json};

use super::revisions::revised;
use super::staging::{dirty, file, finish, get, next, refusal, send, start};

/// The settings file: two local models and two aliases.
fn written() -> String {
    file(
        "\n[[local_model]]\nname = \"chat\"\nsource = \"acme/Chat-GGUF:Q4_K_M\"\n\n\
         [[local_model]]\nname = \"coder\"\nsource = \"acme/Coder-GGUF:Q4_K_M\"\n\n\
         [[alias]]\nname = \"talk\"\nmodel = \"chat\"\n\n\
         [[alias]]\nname = \"write\"\nmodel = \"coder\"\n",
    )
}

/// `method path` at the revision now (E-1.2), with `query` after it and
/// `body`.
pub(super) fn at_revision(
    found: &Discovery,
    method: &str,
    path: &str,
    query: &str,
    body: Option<&Value>,
) -> RawResponse {
    let path = revised(found, path);
    let path = if query.is_empty() {
        path
    } else {
        format!("{path}&{query}")
    };
    let body = body.map(Value::to_string);
    send(found, method, &path, body.as_deref())
}

/// The pointers of a refusal's list (E-1.5).
pub(super) fn pointers(answer: &RawResponse) -> Vec<String> {
    answer.json().unwrap()["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["pointer"].as_str().unwrap().to_owned())
        .collect()
}

/// The names and `pending` of `GET /admin/aliases`' entries.
fn listed(found: &Discovery) -> Vec<(String, Value)> {
    get(found, "/admin/aliases")["aliases"]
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
fn e1_11_e1_1_the_aliases_and_one_alias_are_read_with_the_revision() {
    let (home, gateway, found) = start("e1_11_e1_1_the_aliases_and_one_alias", &written());
    let answer = send(&found, "GET", "/admin/aliases", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    let revision = body["revision"].as_str().unwrap();
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(
        body["aliases"],
        json!([{"name": "talk", "model": "chat", "pending": null},
               {"name": "write", "model": "coder", "pending": null}])
    );
    // One alias, its name matched with letter case ignored (S-9.12).
    let answer = send(&found, "GET", "/admin/aliases/TALK", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.header("etag"),
        Some(format!("\"{revision}\"").as_str())
    );
    assert_eq!(
        answer.json().unwrap(),
        json!({"revision": revision,
               "alias": {"name": "talk", "model": "chat", "pending": null},
               "running": {"name": "talk", "model": "chat"}})
    );
    // No such alias (a model's name is none): 404, with the list.
    for missing in ["nope", "chat"] {
        let answer = send(&found, "GET", &format!("/admin/aliases/{missing}"), None);
        let (status, code, message) = refusal(&answer);
        assert_eq!((status, code.as_str()), (404, "alias_not_found"));
        assert!(message.contains(missing), "{message}");
        assert_eq!(pointers(&answer), [""]);
    }
    finish(home, gateway);
}

#[test]
fn e1_11_e1_6_a_post_stages_an_alias_and_refuses_a_name_in_use() {
    let (home, gateway, found) = start("e1_11_e1_6_a_post_stages_an_alias", &written());
    let alias = json!({"name": "fast", "model": "chat"});
    // The revision is needed; a dry run needs none and stages nothing.
    let sent = alias.to_string();
    let answer = send(&found, "POST", "/admin/aliases", Some(&sent));
    assert_eq!(refusal(&answer).1, "config_revision_required");
    let answer = send(&found, "POST", "/admin/aliases?dry_run=true", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["dry_run"], true);
    assert_eq!(body["changes"][0]["path"], "alias.fast");
    assert!(!dirty(&found));
    let answer = at_revision(&found, "POST", "/admin/aliases", "", Some(&alias));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["revision"],
        get(&found, "/admin/config-dirty")["revision"]
    );
    assert_eq!(
        body["alias"],
        json!({"name": "fast", "model": "chat", "pending": "added"})
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.starts_with("# The owner's comment."), "{staged}");
    assert!(staged.contains("name = \"fast\""), "{staged}");
    assert_eq!(
        listed(&found),
        [
            ("talk".to_owned(), Value::Null),
            ("write".to_owned(), Value::Null),
            ("fast".to_owned(), json!("added"))
        ]
    );
    // A name an alias has, staged or written, letter case ignored: 409.
    for name in ["FAST", "talk"] {
        let sent = json!({"name": name, "model": "coder"});
        let answer = at_revision(&found, "POST", "/admin/aliases", "", Some(&sent));
        let (status, code, _) = refusal(&answer);
        assert_eq!((status, code.as_str()), (409, "alias_exists"), "{name}");
        assert_eq!(
            answer.json().unwrap()["error"]["type"],
            "invalid_request_error"
        );
        assert_eq!(pointers(&answer), ["/name"]);
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    // S-9.12's checks refuse the rest, pointing into the alias sent; a
    // problem it makes for another alias ("write" would point at the new
    // alias "coder") is about the request as a whole.
    let cases = [
        (json!({"name": "default", "model": "chat"}), vec!["/name"]),
        (json!({"name": "coder", "model": "chat"}), vec!["", "/name"]),
        (json!({"name": "loop", "model": "talk"}), vec!["/model"]),
    ];
    for (sent, expected) in cases {
        let answer = at_revision(&found, "POST", "/admin/aliases", "", Some(&sent));
        assert_eq!(refusal(&answer).1, "config_write_rejected", "{sent}");
        assert_eq!(pointers(&answer), expected, "{sent} {}", answer.text());
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), staged);
    finish(home, gateway);
}

#[test]
fn e1_11_e1_6_put_patch_and_delete_change_one_alias_never_renaming_it() {
    let (home, gateway, found) = start("e1_11_e1_6_put_patch_and_delete", &written());
    let one = "/admin/aliases/talk";
    let patch = json!({"model": "coder"});
    let answer = at_revision(&found, "PATCH", one, "", Some(&patch));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["alias"],
        json!({"name": "talk", "model": "coder", "pending": "changed"})
    );
    let answer = at_revision(&found, "PUT", one, "", Some(&json!({"model": "chat"})));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json().unwrap()["alias"],
        json!({"model": "chat", "name": "talk", "pending": null})
    );
    // No renaming: 400 at /name; nothing more staged.
    let before = fs::read_to_string(next(&home)).unwrap();
    let sent = json!({"name": "chatty", "model": "chat"});
    for method in ["PUT", "PATCH"] {
        let answer = at_revision(&found, method, one, "", Some(&sent));
        assert_eq!(refusal(&answer).1, "malformed_request", "{method}");
        assert_eq!(pointers(&answer), ["/name"]);
    }
    assert_eq!(fs::read_to_string(next(&home)).unwrap(), before);
    // A refused change points into the alias sent.
    let answer = at_revision(&found, "PATCH", one, "", Some(&json!({"model": ""})));
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert_eq!(pointers(&answer), ["/model"]);
    // A removal: listed last as removed, still readable, 404 to writes.
    let answer = at_revision(&found, "DELETE", "/admin/aliases/WRITE", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let body = answer.json().unwrap();
    assert_eq!(body["removed"], json!({"alias": "write"}));
    assert_eq!(body["staged"].as_array().unwrap().len(), 1);
    assert_eq!(
        listed(&found),
        [
            ("talk".to_owned(), Value::Null),
            ("write".to_owned(), json!("removed"))
        ]
    );
    let read = get(&found, "/admin/aliases/write");
    assert_eq!(read["alias"]["pending"], "removed");
    assert_eq!(read["running"]["model"], "coder");
    let answer = at_revision(&found, "PATCH", "/admin/aliases/write", "", Some(&patch));
    assert_eq!(refusal(&answer).0, 404);
    // The last one: the list goes from the staged file.
    let answer = at_revision(&found, "DELETE", one, "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(!staged.contains("[[alias]]"), "{staged}");
    assert!(staged.contains("name = \"chat\""), "{staged}");
    finish(home, gateway);
}

#[test]
fn e1_11_e1_5_a_hand_written_alias_table_is_refused_never_dropped() {
    let (home, gateway, found) = start("e1_11_e1_5_a_hand_written_alias_table", &file(""));
    // A hand edit after start: one `[alias]` table, not a list.
    let settings = gateway_conformance::discovery::settings_path(&home);
    let hand = format!("{}\n[alias]\nname = \"x\"\nmodel = \"m\"\n", file(""));
    fs::write(&settings, &hand).unwrap();
    let sent = json!({"name": "new", "model": "m"});
    let answer = at_revision(&found, "POST", "/admin/aliases", "", Some(&sent));
    let (status, code, message) = refusal(&answer);
    assert_eq!(
        (status, code.as_str()),
        (422, "config_write_rejected"),
        "{message}"
    );
    assert!(message.contains("[[alias]]"), "{message}");
    assert_eq!(pointers(&answer), [""]);
    let answer = at_revision(&found, "DELETE", "/admin/aliases/x", "", None);
    assert_eq!(refusal(&answer).1, "config_write_rejected");
    assert!(!dirty(&found));
    assert_eq!(fs::read_to_string(&settings).unwrap(), hand);
    finish(home, gateway);
}
