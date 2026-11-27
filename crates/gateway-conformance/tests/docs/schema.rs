//! The settings schema, `GET /admin/schema`, from outside (E-2.3, E-2.5):
//! who may read it and how it is sent, that it refuses another website
//! (S-3.18), that it is the committed copy `docs/config.schema.json`, and
//! that its sections hold exactly the settings `GET /admin/config` lists,
//! with the same defaults, `applies` and marks.

use std::path::Path;

use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{PAGE_FILE_LIMIT, RawResponse, request_within};
use serde_json::Value;

use super::tests::{cookie, finish, start};

/// The keys with an effect that `GET /admin/config` does not list yet:
/// the agent tools' switch (E-3.1), whose entry comes with them.
const LATER: &[&str] = &["server.mcp_server"];

/// `GET /admin/schema` with `headers`.
fn config_schema(found: &Discovery, headers: &[&str]) -> RawResponse {
    request_within(found.port, "GET", "/admin/schema", headers, PAGE_FILE_LIMIT).unwrap()
}

/// The committed copy, with the line endings Git may have changed put
/// back.
fn committed() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/config.schema.json");
    std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n")
}

/// The schema, read with the key.
fn served(found: &Discovery) -> Value {
    let answer = config_schema(found, &[&found.bearer()]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json().unwrap()
}

/// The shape of the setting `name` (`<section>.<key>`, a table's key as
/// `<section>.<table>.<key>`) in `schema`, if it has one.
fn shape<'a>(schema: &'a Value, name: &str) -> Option<&'a Value> {
    let mut at = schema;
    for part in name.split('.') {
        at = at.get("properties")?.get(part)?;
    }
    Some(at)
}

/// Every key in the schema's sections, as `<section>.<key>`, with its
/// shape: tables' keys inside, entry lists left out.
fn section_keys(schema: &Value) -> Vec<(String, &Value)> {
    fn walk<'a>(prefix: &str, shape: &'a Value, found: &mut Vec<(String, &'a Value)>) {
        let Some(Value::Object(properties)) = shape.get("properties") else {
            return;
        };
        for (name, inner) in properties {
            let named = format!("{prefix}.{name}");
            if inner.get("properties").is_some() {
                walk(&named, inner, found);
            } else {
                found.push((named, inner));
            }
        }
    }
    let mut found = Vec::new();
    for (name, section) in schema["properties"].as_object().unwrap() {
        if section["type"] == "object" {
            walk(name, section, &mut found);
        }
    }
    found
}

#[test]
fn e2_3_schema_served_as_schema_json_with_key_or_cookie() {
    let (home, gateway, found) = start("e2_3_schema_served_as_schema_json_with_key_or_cookie");
    let refused = config_schema(&found, &[]);
    assert_eq!(refused.status, 401, "{}", refused.text());
    let x_api_key = format!("x-api-key: {}", found.api_key);
    let cookie = cookie(&found);
    for headers in [
        &[found.bearer().as_str()][..],
        &[x_api_key.as_str()][..],
        &[cookie.as_str(), "Sec-Fetch-Site: same-origin"][..],
    ] {
        let answer = config_schema(&found, headers);
        assert_eq!(answer.status, 200, "{headers:?}: {}", answer.text());
        assert_eq!(
            answer.header("content-type"),
            Some("application/schema+json")
        );
        let schema = answer.json().unwrap();
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert_eq!(schema["type"], "object");
    }
    // The cookie alone counts only from the page itself (S-3.3).
    for headers in [
        &[cookie.as_str()][..],
        &[cookie.as_str(), "Sec-Fetch-Site: same-site"][..],
    ] {
        assert_eq!(config_schema(&found, headers).status, 401, "{headers:?}");
    }
    finish(home, gateway);
}

#[test]
fn s3_18_e2_3_the_schema_refuses_another_website() {
    let (home, gateway, found) = start("s3_18_e2_3_the_schema_refuses_another_website");
    let cookie = cookie(&found);
    for headers in [
        &[found.bearer().as_str(), "Origin: https://elsewhere.example"][..],
        &[
            cookie.as_str(),
            "Sec-Fetch-Site: cross-site",
            "Origin: https://elsewhere.example",
        ][..],
    ] {
        let answer = config_schema(&found, headers);
        assert_eq!(answer.status, 403, "{headers:?}: {}", answer.text());
        assert_eq!(
            answer.json().unwrap()["error"]["code"],
            "origin_not_allowed",
            "{headers:?}"
        );
    }
    finish(home, gateway);
}

#[test]
fn e2_5_committed_schema_equals_the_served_one() {
    let (home, gateway, found) = start("e2_5_committed_schema_equals_the_served_one");
    let answer = config_schema(&found, &[&found.bearer()]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        answer.text() == committed(),
        "docs/config.schema.json is not what the Gateway serves: run `cargo xtask docs`"
    );
    finish(home, gateway);
}

#[test]
fn e2_3_every_setting_of_get_config_is_in_the_schema_and_back() {
    let (home, gateway, found) = start("e2_3_every_setting_of_get_config_is_in_the");
    let schema = served(&found);
    let answer = request_within(
        found.port,
        "GET",
        "/admin/config",
        &[&found.bearer()],
        PAGE_FILE_LIMIT,
    )
    .unwrap();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let config = answer.json().unwrap();
    let settings = config["settings"].as_object().unwrap();
    assert!(settings.len() > 40, "{settings:?}");
    for (name, entry) in settings {
        let Some(found) = shape(&schema, name) else {
            panic!("{name} is not in the schema");
        };
        assert_eq!(found["x-applies"], entry["applies"], "{name}");
        assert!(
            found["description"]
                .as_str()
                .is_some_and(|words| !words.is_empty()),
            "{name}"
        );
        // A default the Gateway works out, or none, is said in words.
        match found.get("default") {
            Some(default) => assert_eq!(*default, entry["default"], "{name}"),
            None => assert!(
                entry["default"].is_null() || entry["default"].is_string(),
                "{name}: {entry}"
            ),
        }
        let by_hand = found.get("x-changeable") == Some(&Value::Bool(false));
        if entry["source"] != "environment" {
            assert_eq!(!by_hand, entry["changeable"] == true, "{name}");
        }
        let secret = entry.get("status").is_some();
        assert_eq!(
            found.get("writeOnly") == Some(&Value::Bool(true)),
            secret,
            "{name}"
        );
        assert!(found.get("x-no-effect").is_none(), "{name}");
    }
    for (name, found) in section_keys(&schema) {
        if found.get("x-no-effect") == Some(&Value::Bool(true)) {
            assert!(!settings.contains_key(&name), "{name}");
            assert!(found.get("x-applies").is_none(), "{name}");
        } else if !LATER.contains(&name.as_str()) {
            assert!(settings.contains_key(&name), "{name} has no entry");
        }
    }
    finish(home, gateway);
}

#[test]
fn e2_3_served_schema_describes_every_entry_key() {
    let (home, gateway, found) = start("e2_3_served_schema_describes_every_entry_key");
    let schema = served(&found);
    let mut lists = 0;
    for (name, list) in schema["properties"].as_object().unwrap() {
        if list["type"] != "array" {
            continue;
        }
        lists += 1;
        let items = &list["items"];
        assert_eq!(items["additionalProperties"], false, "{name}");
        let keys = items["properties"].as_object();
        assert!(keys.is_some_and(|keys| !keys.is_empty()), "{name}: {list}");
        for (key, shape) in keys.into_iter().flatten() {
            assert!(
                shape["description"]
                    .as_str()
                    .is_some_and(|words| !words.is_empty()),
                "{name}.{key}"
            );
        }
    }
    assert_eq!(lists, 7);
    // S-11.1: a local model's source is required; S-2.12: a connection's
    // key is a secret; S-11.24: a model's env is changed only by hand.
    let local = &schema["properties"]["local_model"]["items"];
    assert!(
        local["required"]
            .as_array()
            .unwrap()
            .contains(&Value::from("source"))
    );
    assert_eq!(local["properties"]["env"]["x-changeable"], false);
    assert_eq!(
        schema["properties"]["endpoint"]["items"]["properties"]["api_key"]["writeOnly"],
        true
    );
    finish(home, gateway);
}
