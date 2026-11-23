use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{Change, Context, changes};
use crate::settings::view::entries::{Applies, Entry, Source};

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn change(path: &str, running: Value, pending: Value, applies: Applies) -> Change {
    Change {
        path: path.to_owned(),
        running,
        pending,
        applies,
        secret: false,
    }
}

/// The file running and the staged one of [`s2_8_rows_name_paths_and_applies`].
fn two_files() -> (Map<String, Value>, Map<String, Value>) {
    let running = object(&json!({
        "config-version": 0,
        "local": {"max_loaded_models": 1, "idle_unload_seconds": 5},
        "stt": {"window_seconds": 15},
        "local_model": [
            {"name": "m", "source": "a", "context": 4096},
            {"name": "gone", "source": "b"}
        ],
        "profile": [{"name": "default", "models": ["m"]}, {"name": "other", "models": []}],
        "endpoint": [{"id": "openai", "base_url": "https://a.example"}]
    }));
    let pending = object(&json!({
        "config-version": 0,
        "local": {"max_loaded_models": 2},
        "stt": {"window_seconds": 15},
        "local_model": [
            {"name": "m", "source": "a", "context": 8192, "default_temperature": 0.5},
            {"name": "new", "source": "c"}
        ],
        "profile": [{"name": "default", "models": []}, {"name": "other", "models": ["m"]}],
        "endpoint": [{"id": "openai", "base_url": "https://b.example"}],
        "ui": {"favorite_models": ["m"]}
    }));
    (running, pending)
}

#[test]
fn s2_8_rows_name_paths_and_applies() {
    let (running, pending) = two_files();
    // The value in effect comes from the settings' entries.
    let mut settings = BTreeMap::new();
    settings.insert(
        "local.idle_unload_seconds".to_owned(),
        Entry {
            value: Some(json!(5)),
            default: json!(0),
            source: Source::File,
            applies: Applies::Apply,
            changeable: true,
            status: None,
            hint: None,
            cache: None,
        },
    );
    let context = Context {
        settings: &settings,
        running_profile: Some("default"),
    };
    let rows = changes(&running, &pending, &context);
    assert_eq!(
        rows,
        [
            change(
                "local.max_loaded_models",
                json!(1),
                json!(2),
                Applies::NextLoad
            ),
            change(
                "local.idle_unload_seconds",
                json!(5),
                Value::Null,
                Applies::Apply
            ),
            change(
                "local_model.m.context",
                json!(4096),
                json!(8192),
                Applies::NextLoad
            ),
            change(
                "local_model.m.default_temperature",
                Value::Null,
                json!(0.5),
                Applies::Apply
            ),
            change(
                "local_model.gone",
                json!({"name": "gone", "source": "b"}),
                Value::Null,
                Applies::Apply
            ),
            change(
                "local_model.new",
                Value::Null,
                json!({"name": "new", "source": "c"}),
                Applies::Apply
            ),
            change(
                "profile.default.models",
                json!(["m"]),
                json!([]),
                Applies::NextStart
            ),
            change(
                "profile.other.models",
                json!([]),
                json!(["m"]),
                Applies::Apply
            ),
            change(
                "endpoint.openai.base_url",
                json!("https://a.example"),
                json!("https://b.example"),
                Applies::Apply
            ),
            change(
                "ui.favorite_models",
                Value::Null,
                json!(["m"]),
                Applies::Apply
            ),
        ]
    );
    assert!(rows.iter().any(Change::needs_restart));
}

#[test]
fn s2_8_secret_rows_show_only_stars_or_null() {
    // Saved keys carry a mark telling two saves apart; rows never show it.
    let running = object(&json!({
        "hf": {"token": "***aaa"},
        "endpoint": [{"id": "openai", "api_key": "***"}],
        "tools": {"web_search": {"api_key": "${SEARCH}"}}
    }));
    let pending = object(&json!({
        "hf": {"token": "***bbb"},
        "endpoint": [{"id": "openai"}, {"id": "new", "api_key": "***ccc"}],
        "tools": {"web_search": {"api_key": ""}}
    }));
    let settings = BTreeMap::new();
    let context = Context {
        settings: &settings,
        running_profile: None,
    };
    let rows = changes(&running, &pending, &context);
    let secret = |path: &str, running: Value, pending: Value| Change {
        secret: true,
        ..change(path, running, pending, Applies::Apply)
    };
    assert_eq!(
        rows,
        [
            Change {
                applies: Applies::NextRequest,
                ..secret("hf.token", json!("***"), json!("***"))
            },
            secret("endpoint.openai.api_key", json!("***"), Value::Null),
            change(
                "endpoint.new",
                Value::Null,
                json!({"id": "new", "api_key": "***"}),
                Applies::Apply
            ),
            secret("tools.web_search.api_key", json!("***"), Value::Null),
        ]
    );
    let text = serde_json::to_string(&rows).unwrap();
    assert!(!text.contains("aaa") && !text.contains("SEARCH"), "{text}");
}
