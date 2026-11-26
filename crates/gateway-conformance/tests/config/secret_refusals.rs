//! Milestone 16.12 (feature 29a, part 29a-2 d): the refusals of
//! `/admin/secrets` (E-1.14), split from `secrets.rs` to keep it under 500
//! lines: no such secret or connection (a connection the staged edit
//! removes included), the Gateway's own key (S-2.11), bad bodies, new
//! `${NAME}` references (decision 477), `"***"` with no key of its own
//! (S-2.7), the web search's key with no section (S-2.6) and `HF_TOKEN`
//! deciding the token (S-17.8). Every refusal stages nothing.

use std::fs;

use gateway_conformance::GatewayCommand;
use gateway_conformance::discovery::start_live;
use serde_json::{Value, json};

use super::aliases::{at_revision, pointers};
use super::revisions::revised;
use super::secrets::{NEW_KEY, TOKEN, anywhere, listed, start_with, write, written};
use super::staging::{dirty, file, finish, get, home_with, next, refusal, send};

#[test]
fn e1_14_s2_7_s2_11_refusals_stage_nothing() {
    let (home, gateway, found) = start_with(
        "e1_14_s2_7_refusals_stage_nothing",
        &written("https://api.anthropic.com/v1"),
        &[],
    );
    let key = json!({"value": NEW_KEY});
    // No such secret, or no such connection: 404.
    for (method, name) in [
        ("PUT", "nope"),
        ("PUT", "endpoint.absent.api_key"),
        ("DELETE", "endpoint.absent.api_key"),
        ("DELETE", "server.bind"),
    ] {
        let body = (method == "PUT").then_some(&key);
        let answer = write(&found, method, name, "", body);
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (404, "secret_not_found"),
            "{method} {name}"
        );
        assert_eq!(pointers(&answer), [""]);
    }
    // The Gateway's own key: only by hand (S-2.11).
    for method in ["PUT", "DELETE"] {
        let body = (method == "PUT").then_some(&key);
        let answer = write(&found, method, "server.api_key", "", body);
        assert_eq!(
            refusal(&answer),
            (
                422,
                "config_write_rejected".to_owned(),
                "these settings can only be changed by editing gateway.toml: server.api_key"
                    .to_owned()
            )
        );
    }
    // Bad bodies: 400, the text sent never quoted.
    for (body, pointer) in [
        (json!({"value": ""}), "/value"),
        (json!({"value": "line-one\nline-two"}), "/value"),
        (json!({"value": "line-one\n"}), "/value"),
        (json!({"value": "a-key", "variable": "B"}), ""),
        (json!({}), ""),
        (json!({"key": "a-key"}), "/key"),
    ] {
        let answer = write(&found, "PUT", "endpoint.claude.api_key", "", Some(&body));
        let (status, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (400, "malformed_request"),
            "{body}"
        );
        assert_eq!(pointers(&answer), [pointer], "{body}");
        assert!(
            !message.contains("line-one") && !message.contains("a-key"),
            "{message}"
        );
    }
    // A new reference, as a variable or inside key text (decision 477).
    for (body, pointer) in [
        (json!({"variable": "OTHER_VAR"}), "/variable"),
        (json!({"variable": "NAMED_KEY"}), "/variable"),
        (json!({"value": "sk-${OTHER_VAR}"}), "/value"),
    ] {
        let answer = write(&found, "PUT", "endpoint.claude.api_key", "", Some(&body));
        let (status, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (422, "config_write_rejected"),
            "{body}"
        );
        assert!(
            message.contains(
                "endpoint.claude.api_key: a ${...} reference can only be added by editing gateway.toml"
            ),
            "{message}"
        );
        assert_eq!(pointers(&answer), [pointer], "{body}");
    }
    assert!(!dirty(&found));
    // The same reference where it already is: kept as written.
    let sent = json!({"variable": "NAMED_KEY"});
    let answer = write(&found, "PUT", "endpoint.named.api_key", "", Some(&sent));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let named = answer.json().unwrap()["secret"].clone();
    assert_eq!(
        (&named["status"], &named["variable"], &named["pending"]),
        (&json!("set"), &json!("NAMED_KEY"), &Value::Null)
    );
    let staged = fs::read_to_string(next(&home)).unwrap();
    assert!(staged.contains("api_key = \"${NAMED_KEY}\""), "{staged}");
    finish(home, gateway);
}

#[test]
fn e1_14_s2_6_the_web_search_key_needs_its_section_in_the_file() {
    let (home, gateway, found) = start_with(
        "e1_14_s2_6_the_web_search_key_needs_its_section",
        &file(""),
        &[],
    );
    // A key with no [tools.web_search] would have no place in the file
    // (S-2.6 shows a saved one only with its section), so the next write
    // would drop it: refused, nothing staged.
    let name = "tools.web_search.api_key";
    let answer = write(&found, "PUT", name, "", Some(&json!({"value": NEW_KEY})));
    let (status, code, message) = refusal(&answer);
    assert_eq!(
        (status, code.as_str()),
        (422, "config_write_rejected"),
        "{message}"
    );
    assert!(message.contains("[tools.web_search]"), "{message}");
    assert!(!message.contains(NEW_KEY), "{message}");
    assert_eq!(pointers(&answer), ["/value"]);
    assert!(!dirty(&found));
    // Clearing it stages nothing harmful.
    let answer = write(&found, "DELETE", name, "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["secret"]["status"], "missing");
    finish(home, gateway);
}

#[test]
fn e1_14_s17_8_s2_7_while_hf_token_decides_only_new_token_text_is_refused() {
    const VARIABLE: &str = "hf_from_the_environment_0003";
    // A token saved from the page first, then a start where HF_TOKEN
    // decides.
    let home = home_with("e1_14_s17_8_while_hf_token_decides", &file(""));
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    let answer = write(
        &found,
        "PUT",
        "hf.token",
        "",
        Some(&json!({"value": TOKEN})),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = send(
        &found,
        "POST",
        &revised(&found, "/admin/config-apply"),
        None,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    gateway.kill().unwrap();
    let command = GatewayCommand::new(&home).env("HF_TOKEN", VARIABLE);
    let (gateway, found) = start_live(&home, command).unwrap();
    assert_eq!(
        listed(&found, "hf.token"),
        json!({"name": "hf.token", "status": "set", "hint": "hf_\u{2026}0003", "variable": null,
               "used_by": ["hf"], "changeable": false, "pending": null})
    );
    // New token text: refused as S-2.7 and S-17.8 say.
    let answer = write(
        &found,
        "PUT",
        "hf.token",
        "",
        Some(&json!({"value": "hf_new_text_0009"})),
    );
    assert_eq!(
        refusal(&answer),
        (
            422,
            "set_by_environment".to_owned(),
            "The Hugging Face token is set by the environment variable HF_TOKEN.".to_owned()
        )
    );
    assert_eq!(pointers(&answer), ["/value"]);
    // A new reference: refused as every new reference is (decision 477).
    let answer = write(
        &found,
        "PUT",
        "hf.token",
        "",
        Some(&json!({"variable": "MY_TOKEN"})),
    );
    let (status, code, _) = refusal(&answer);
    assert_eq!((status, code.as_str()), (422, "config_write_rejected"));
    assert_eq!(pointers(&answer), ["/variable"]);
    assert!(!dirty(&found));
    // "***" keeps the saved token, as PUT /admin/config takes it.
    let answer = write(
        &found,
        "PUT",
        "hf.token",
        "",
        Some(&json!({"value": "***"})),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["secret"]["hint"], "hf_\u{2026}0003");
    // A removal is still staged; the variable is never changed.
    let answer = write(&found, "DELETE", "hf.token", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["secret"]["hint"], "hf_\u{2026}0003");
    let leaks = anywhere(&home, &[], &[TOKEN]);
    assert!(leaks.is_empty(), "{leaks:?}");
    finish(home, gateway);
}

#[test]
fn e1_14_s2_7_s16_1_no_key_is_copied_and_a_removed_connection_is_404() {
    let settings = format!(
        "{}\n[[endpoint]]\nid = \"bare\"\nbase_url = \"https://bare.example/v1\"\n\n\
         [[endpoint]]\nid = \"dotted.id\"\nbase_url = \"https://dotted.example/v1\"\n",
        written("https://api.anthropic.com/v1")
    );
    let (home, gateway, found) = start_with("e1_14_s2_7_no_key_is_copied", &settings, &[]);
    // "***" with no key of its own: refused, the other connection's key
    // never copied (S-2.7).
    for name in ["endpoint.bare.api_key", "hf.token"] {
        let answer = write(&found, "PUT", name, "", Some(&json!({"value": "***"})));
        let (status, code, message) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (422, "config_write_rejected"),
            "{name}"
        );
        assert!(
            message.contains(&format!("{name}: there is no saved key to keep")),
            "{message}"
        );
        assert_eq!(pointers(&answer), ["/value"]);
    }
    assert!(!dirty(&found));
    assert_eq!(listed(&found, "endpoint.bare.api_key")["status"], "missing");
    // Any id S-16.1 allows names its key, dots included.
    let name = "endpoint.dotted.id.api_key";
    assert_eq!(listed(&found, name)["status"], "missing");
    let answer = write(&found, "PUT", name, "", Some(&json!({"value": NEW_KEY})));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["secret"]["hint"], "sk-\u{2026}9876");
    // A connection the staged edit removes: listed as removed, 404 to
    // writes, and nothing staged by them.
    let answer = at_revision(&found, "DELETE", "/admin/endpoints/named", "", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let named = listed(&found, "endpoint.named.api_key");
    assert_eq!(
        (&named["pending"], &named["changeable"]),
        (&json!("removed"), &json!(false))
    );
    let staged = fs::read(next(&home)).unwrap();
    let before = get(&found, "/admin/secrets")["revision"].clone();
    for (method, body) in [("PUT", Some(json!({"value": NEW_KEY}))), ("DELETE", None)] {
        let answer = write(&found, method, "endpoint.named.api_key", "", body.as_ref());
        let (status, code, _) = refusal(&answer);
        assert_eq!(
            (status, code.as_str()),
            (404, "secret_not_found"),
            "{method}"
        );
    }
    assert_eq!(fs::read(next(&home)).unwrap(), staged);
    assert_eq!(get(&found, "/admin/secrets")["revision"], before);
    finish(home, gateway);
}
