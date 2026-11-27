use serde_json::{Value, json};

use super::{schema, value};
use crate::docs::openapi::document;
use crate::http::registry::ROUTES;
use crate::settings::keys::{NAMES, shape};
use crate::settings::schema::{Rule, Shape, VERSION};
use crate::settings::view::entries::SETTINGS;

/// The keys of E-3.1 that `GET /admin/config` does not list yet.
const LATER: &[&str] = &["server.mcp_server"];

/// The built schema.
fn made() -> Value {
    value().unwrap()
}

/// The shape of `name` (`<section>.<key>`, or a table's key as
/// `<section>.<table>.<key>`) in `schema`.
fn key<'a>(schema: &'a Value, name: &str) -> &'a Value {
    let mut at = schema;
    for part in name.split('.') {
        at = &at["properties"][part];
    }
    assert!(at.is_object(), "{name} is in the schema");
    at
}

/// Every key of the sections, as `<section>.<key>`, with whether it has
/// an effect.
fn section_keys() -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for name in NAMES {
        let Some(Shape::Section(keys)) = shape(name) else {
            continue;
        };
        for one in keys {
            match one.rule {
                Rule::Table(inner) => {
                    for inner in inner {
                        found.push((format!("{name}.{}.{}", one.name, inner.name), inner.used));
                    }
                }
                _ => found.push((format!("{name}.{}", one.name), one.used)),
            }
        }
    }
    found
}

#[test]
fn e2_3_the_schema_is_json_schema_2020_12_in_the_spec_s_order() {
    let made = made();
    assert_eq!(
        made["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(made["type"], "object");
    assert_eq!(made["additionalProperties"], false);
    assert_eq!(made["required"], json!([VERSION]));
    let names: Vec<&String> = made["properties"].as_object().unwrap().keys().collect();
    let mut expected = vec![VERSION];
    expected.extend(NAMES);
    assert_eq!(names, expected);
    assert_eq!(made["properties"][VERSION]["const"], 0);
    assert_eq!(made["properties"][VERSION]["type"], "integer");
    // The same text every time, naming no folder of this computer.
    let text = schema().unwrap();
    assert_eq!(text, schema().unwrap());
    assert!(!text.contains(":\\\\"), "no Windows path");
    for name in NAMES {
        let words = made["properties"][*name]["description"].as_str();
        assert!(words.is_some_and(|words| !words.is_empty()), "{name}");
    }
}

#[test]
fn e2_3_section_keys_have_type_default_range_and_marks() {
    let made = made();
    for (name, _) in section_keys() {
        let found = key(&made, &name);
        let words = found["description"].as_str();
        assert!(
            words.is_some_and(|words| words.ends_with('.')),
            "{name}: {found}"
        );
        assert!(
            found.get("type").is_some() || found.get("anyOf").is_some(),
            "{name} has a type: {found}"
        );
    }
    for setting in SETTINGS {
        let found = key(&made, setting.name);
        let applies = serde_json::to_value(setting.applies()).unwrap();
        assert_eq!(found["x-applies"], applies, "{}", setting.name);
    }
    assert_eq!(
        *key(&made, "timeouts.load_stall_seconds"),
        json!({
            "type": "integer",
            "minimum": 1,
            "description": "A model load fails after this many seconds without progress.",
            "default": 600,
            "x-applies": "next_load",
        })
    );
    let fraction = key(&made, "local.vram_fraction");
    assert_eq!(
        (
            &fraction["type"],
            &fraction["minimum"],
            &fraction["maximum"],
            &fraction["default"]
        ),
        (&json!("number"), &json!(0.1), &json!(1.0), &json!(0.97))
    );
    let level = key(&made, "server.log_level");
    assert_eq!(
        level["enum"],
        json!(["error", "warn", "info", "debug", "trace"])
    );
    assert_eq!(level["default"], "info");
    assert_eq!(level["x-applies"], "apply");
    let port = key(&made, "server.lan_port");
    assert_eq!(
        (&port["minimum"], &port["maximum"]),
        (&json!(1), &json!(65_535))
    );
    let count = key(&made, "tools.web_search.max_count");
    assert_eq!(
        (&count["type"], &count["maximum"]),
        (&json!("integer"), &json!(255))
    );
    assert_eq!(key(&made, "local.scan_dirs")["type"], "array");
    assert_eq!(key(&made, "stt.vocabulary")["items"]["type"], "string");
    assert_eq!(
        key(&made, "tools")["properties"]["web_search"]["type"],
        "object"
    );
    // A default the Gateway works out, or none, is only said in words
    // (decision 514).
    for name in [
        "local.cache_dir",
        "local.model_storage_dir",
        "hf.cache_dir",
        "local.max_queue",
        "downloads.hub",
        "hf.token",
        "server.api_key",
    ] {
        assert!(key(&made, name).get("default").is_none(), "{name}");
    }
    assert!(
        key(&made, "local.cache_dir")["description"]
            .as_str()
            .unwrap()
            .contains("Default:")
    );
}

#[test]
fn e2_3_hand_edit_secret_and_no_effect_marks_match_the_key_lists() {
    let made = made();
    for setting in SETTINGS {
        let found = key(&made, setting.name);
        assert_eq!(
            found.get("x-changeable") == Some(&json!(false)),
            setting.hand_edit,
            "{}",
            setting.name
        );
        assert_eq!(
            found.get("writeOnly") == Some(&json!(true)),
            setting.secret,
            "{}",
            setting.name
        );
    }
    for (name, used) in section_keys() {
        let found = key(&made, &name);
        assert_eq!(
            found.get("x-no-effect") == Some(&json!(true)),
            !used,
            "{name}"
        );
        if !used {
            assert!(found.get("x-applies").is_none(), "{name}");
            assert!(found.get("default").is_none(), "{name}");
        }
        let listed = SETTINGS.iter().any(|setting| setting.name == name);
        assert_eq!(listed, used && !LATER.contains(&name.as_str()), "{name}");
    }
    assert_eq!(key(&made, "server.bind")["x-changeable"], false);
    assert_eq!(key(&made, "hf.token")["writeOnly"], true);
    assert_eq!(key(&made, "local.llama_backend")["x-no-effect"], true);
}

#[test]
fn e2_3_entry_lists_are_lists_of_tables_for_now() {
    let made = made();
    for name in NAMES {
        if let Some(Shape::Entries { .. }) = shape(name) {
            let found = &made["properties"][*name];
            assert_eq!(found["type"], "array", "{name}");
            assert_eq!(found["items"]["type"], "object", "{name}");
        }
    }
}

#[test]
fn e2_3_configuration_bodies_refer_to_the_schema() {
    let document: Value = serde_json::from_str(&document(&ROUTES).unwrap()).unwrap();
    let shapes = &document["components"]["schemas"];
    for (shape, field) in [
        ("ConfigAnswer", "config"),
        ("StageRequest", "config"),
        ("PendingConfig", "config"),
    ] {
        let found = &shapes[shape]["properties"][field];
        let reference = found
            .get("$ref")
            .or_else(|| found.pointer("/anyOf/0/$ref"))
            .cloned();
        assert_eq!(reference, Some(json!("/admin/schema")), "{shape}: {found}");
    }
}
