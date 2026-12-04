//! Scoped keys, from outside (E-1.17, E-1.18, E-2.2): a named key made with
//! a scope is refused, before the route runs, what its scope does not
//! allow, with 403 `api_key_scope_refused`; a dry run needs only `read`;
//! the list shows each key's scope and when it was last used; and the
//! OpenAPI document marks each operation's lowest scope as `x-scope`.

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{PAGE_FILE_LIMIT, RawResponse, request_within};
use serde_json::{Value, json};

use super::tests::{finish, send, start};

/// `POST /admin/api-keys` with the Gateway's key and `body`.
pub(super) fn create(found: &Discovery, body: &Value) -> RawResponse {
    let headers = [found.bearer(), "Content-Type: application/json".to_owned()];
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    send(
        found,
        "POST",
        "/admin/api-keys",
        &headers,
        Some(&body.to_string()),
    )
}

/// A new key named `name` with `scope`, as its bearer header.
pub(super) fn key_with(found: &Discovery, name: &str, scope: &str) -> String {
    let made = create(found, &json!({"name": name, "scope": scope}));
    assert_eq!(made.status, 201, "{}", made.text());
    let made = made.json().unwrap();
    assert_eq!(made["scope"], scope);
    format!("Authorization: Bearer {}", made["key"].as_str().unwrap())
}

/// `method path` with `header` and, when given, a JSON `body`.
pub(super) fn call(
    found: &Discovery,
    header: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> RawResponse {
    let text = body.map(Value::to_string);
    let headers = [header, "Content-Type: application/json"];
    send(found, method, path, &headers, text.as_deref())
}

/// The revision now and the configuration as `GET /admin/config` shows it.
pub(super) fn config(found: &Discovery) -> (String, Value) {
    let answer = call(found, &found.bearer(), "GET", "/admin/config", None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = answer.json().unwrap();
    (
        answer["revision"].as_str().unwrap().to_owned(),
        answer["config"].clone(),
    )
}

/// `config` with `local.max_loaded_models` set to `models`.
pub(super) fn with_models(config: &Value, models: u64) -> Value {
    let mut edited = config.clone();
    edited["local"]["max_loaded_models"] = json!(models);
    json!({"config": edited})
}

/// Whether anything is staged.
pub(super) fn dirty(found: &Discovery) -> bool {
    let answer = call(found, &found.bearer(), "GET", "/admin/config-dirty", None);
    answer.json().unwrap()["dirty"].as_bool().unwrap()
}

/// Asserts `answer` is E-1.18's refusal for `scope` and `asked`.
pub(super) fn assert_scope_refused(answer: &RawResponse, scope: &str, asked: &str) {
    assert_eq!(answer.status, 403, "{asked}: {}", answer.text());
    let error = &answer.json().unwrap()["error"];
    assert_eq!(error["code"], "api_key_scope_refused", "{asked}");
    assert_eq!(error["type"], "authentication_error", "{asked}");
    assert_eq!(
        error["message"],
        format!("This API key's scope ({scope}) does not allow this: {asked}."),
    );
}

#[test]
fn e1_18_e1_17_a_read_key_reads_and_tries_but_changes_nothing() {
    let (home, gateway, found) = start("e1_18_a_read_key");
    let read = key_with(&found, "reader", "read");
    let (revision, config) = config(&found);
    for path in ["/admin/config", "/admin/config-log", "/admin/status"] {
        let answer = call(&found, &read, "GET", path, None);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    }
    let staged = with_models(&config, 3);
    let write = format!("/admin/config?revision={revision}");
    let answer = call(&found, &read, "PUT", &write, Some(&staged));
    assert_scope_refused(&answer, "read", "PUT /admin/config");
    assert!(!dirty(&found));
    // A model request needs only read (E-1.18): not a scope refusal.
    let answer = call(
        &found,
        &read,
        "POST",
        "/v1/embeddings",
        Some(&json!({"input": "a"})),
    );
    let code = answer.json().unwrap()["error"]["code"].clone();
    assert_ne!(code, "api_key_scope_refused", "{}", answer.text());
    assert_ne!(answer.status, 403, "{}", answer.text());
    // A dry run needs only read (E-1.4).
    let answer = call(
        &found,
        &read,
        "PUT",
        "/admin/config?dry_run=true",
        Some(&staged),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap()["dry_run"], true);
    assert!(!dirty(&found));
    for (method, path, asked) in [
        ("POST", "/admin/config-apply", "POST /admin/config-apply"),
        ("POST", "/admin/config-revert", "POST /admin/config-revert"),
        ("GET", "/admin/api-keys", "GET /admin/api-keys"),
        ("POST", "/admin/unload-model", "POST /admin/unload-model"),
    ] {
        let answer = call(&found, &read, method, path, Some(&json!({})));
        assert_scope_refused(&answer, "read", asked);
    }
    // No key reaches the log routes (S-21.2).
    let answer = call(&found, &read, "GET", "/admin/logs", None);
    assert_eq!(answer.status, 403);
    assert_eq!(answer.json().unwrap()["error"]["code"], "sign_in_required");
    // The list: its scope, and its last use to the minute.
    let listed = call(&found, &found.bearer(), "GET", "/admin/api-keys", None);
    let row = listed.json().unwrap()["keys"][0].clone();
    assert_eq!(row["scope"], "read");
    let used = row["last_used_at"].as_str().unwrap();
    assert!(used.ends_with(":00Z"), "{used}");
    finish(home, gateway);
}

#[test]
fn e1_18_e1_17_a_stage_key_stages_but_never_applies_or_makes_keys() {
    let (home, gateway, found) = start("e1_18_a_stage_key");
    let stage = key_with(&found, "agent", "stage");
    let (revision, config) = config(&found);
    let write = format!("/admin/config?revision={revision}");
    let answer = call(
        &found,
        &stage,
        "PUT",
        &write,
        Some(&with_models(&config, 3)),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(dirty(&found));
    let revision = answer.json().unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    let apply = format!("/admin/config-apply?revision={revision}");
    assert_scope_refused(
        &call(&found, &stage, "POST", &apply, None),
        "stage",
        "POST /admin/config-apply",
    );
    let refused = [
        ("POST", "/admin/api-keys", "POST /admin/api-keys"),
        (
            "PUT",
            "/admin/secrets/hf.token",
            "PUT /admin/secrets/{name}",
        ),
        ("DELETE", "/admin/hf/token", "DELETE /admin/hf/token"),
        ("POST", "/shutdown", "POST /shutdown"),
    ];
    for (method, path, asked) in refused {
        let body = json!({"name": "more", "value": "x"});
        let answer = call(&found, &stage, method, path, Some(&body));
        assert_scope_refused(&answer, "stage", asked);
    }
    // Still running, still staged, and only one key.
    assert!(dirty(&found));
    let listed = call(&found, &found.bearer(), "GET", "/admin/api-keys", None);
    assert_eq!(listed.json().unwrap()["keys"].as_array().unwrap().len(), 1);
    // A scope that is not one of the three: 400 (E-1.17).
    let bad = create(&found, &json!({"name": "x", "scope": "owner"}));
    assert_eq!(bad.status, 400);
    let bad = bad.json().unwrap();
    assert_eq!(bad["error"]["code"], "malformed_request");
    assert_eq!(bad["error"]["errors"][0]["pointer"], "/scope");
    finish(home, gateway);
}

#[test]
fn e2_2_e1_18_the_document_marks_each_operation_s_scope() {
    let (home, gateway, found) = start("e2_2_x_scope");
    let bearer = found.bearer();
    let answer = request_within(
        found.port,
        "GET",
        "/openapi.json",
        &[&bearer],
        PAGE_FILE_LIMIT,
    )
    .unwrap();
    assert_eq!(answer.status, 200);
    let document = answer.json().unwrap();
    for (path, method, scope) in [
        ("/health", "get", "none"),
        ("/admin/config", "get", "read"),
        ("/admin/config", "put", "stage"),
        ("/admin/config-apply", "post", "admin"),
        ("/admin/config-log", "get", "read"),
        ("/admin/api-keys", "get", "admin"),
        ("/admin/secrets/{name}", "put", "admin"),
        ("/admin/hf/token/validate", "post", "read"),
    ] {
        assert_eq!(
            document["paths"][path][method]["x-scope"], scope,
            "{method} {path}"
        );
    }
    finish(home, gateway);
}

#[test]
fn e1_18_e1_4_a_read_key_cannot_revert_by_asking_a_dry_run() {
    let (home, gateway, found) = start("e1_18_no_dry_run_revert");
    let read = key_with(&found, "reader", "read");
    let (revision, config) = config(&found);
    let write = format!("/admin/config?revision={revision}");
    let staged = call(
        &found,
        &found.bearer(),
        "PUT",
        &write,
        Some(&with_models(&config, 3)),
    );
    assert_eq!(staged.status, 200, "{}", staged.text());
    // The revert takes no dry run (E-1.4): a read key is refused, and
    // nothing is reverted.
    let path = "/admin/config-revert?dry_run=true";
    let answer = call(&found, &read, "POST", path, None);
    assert_scope_refused(&answer, "read", "POST /admin/config-revert");
    assert!(dirty(&found));
    finish(home, gateway);
}
