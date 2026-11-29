//! The model server's own routes from outside (S-4.10 to S-4.12, S-4.1's
//! `model` query parameter, S-9.11's rows, S-4.16): what the caller gets
//! and what the fake llama-server is asked.

use gateway_fakes::llama::Control;
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";

#[test]
fn s4_10_s3_2_tokenize_and_detokenize_reach_the_model_server() {
    let setup = Setup::new(
        "s4_10_s3_2_tokenize_and_detokenize_reach_the_model_server",
        &Control::default(),
        &[NAME],
        "",
    );
    // One model known: `{"content": ...}` is enough, keyless from here.
    let answer = setup.post(
        "/tokenize",
        r#"{"content": "hi", "conversation_id": "c"}"#,
        false,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json().unwrap(), json!({"tokens": [104, 105]}));
    let answer = setup.post(
        "/detokenize",
        &json!({"model": NAME, "tokens": [104, 105]}).to_string(),
        true,
    );
    assert_eq!(answer.json().unwrap(), json!({"content": "hi"}));
    let tokenized = setup.received("/tokenize");
    assert_eq!(tokenized.len(), 1);
    assert_eq!(
        tokenized[0].json().unwrap(),
        json!({"content": "hi", "model": NAME})
    );
    let key = format!("Bearer {}", setup.server_key());
    for one in tokenized.iter().chain(&setup.received("/detokenize")) {
        assert_eq!(one.header("authorization"), Some(key.as_str()));
        assert_eq!(one.header("cookie"), None);
    }
    let missing = setup.post("/tokenize", r#"{"model": "nope", "content": "a"}"#, true);
    assert_eq!(error(&missing).1, "model_not_found");
    setup.finish();
}

#[test]
fn s4_11_s4_1_s4_16_props_are_the_model_server_s_changed_for_the_gateway() {
    let setup = Setup::new(
        "s4_11_s4_1_s4_16_props_are_the_model_server_s_changed_for_the_gateway",
        &Control::default(),
        &[NAME],
        "",
    );
    for path in ["/props", "/props/?model=tiny&x=1"] {
        let answer = setup.get(path, false);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        let props: Value = answer.json().unwrap();
        assert_eq!(props["model_path"], NAME);
        assert!(
            props["build_info"]
                .as_str()
                .unwrap()
                .starts_with("runvil-gateway/")
        );
        assert_eq!(props["endpoint_props"], false);
        assert_eq!(props["endpoint_slots"], true);
        assert_eq!(props["endpoint_metrics"], true);
        assert_eq!(props["default_generation_settings"]["n_ctx"], 4096);
        assert_eq!(props["total_slots"], 1);
        for gone in ["ui", "cors_proxy_enabled"] {
            assert!(props.get(gone).is_none(), "{gone}");
        }
    }
    assert!(
        setup
            .received("/props")
            .iter()
            .all(|asked| asked.target == "/props")
    );
    let missing = setup.get("/props?model=nope", true);
    assert_eq!(error(&missing).1, "model_not_found");
    // Other methods on llama-server's paths stay not found (S-4.16).
    let posted = setup.post("/props", "{}", true);
    assert_eq!(error(&posted).1, "route_not_found");
    setup.finish();
}

#[test]
fn s4_12_s9_11_metrics_and_slots_pass_on_unchanged() {
    let setup = Setup::new(
        "s4_12_s9_11_metrics_and_slots_pass_on_unchanged",
        &Control::default(),
        &[NAME],
        "[[alias]]\nname = \"small\"\nmodel = \"tiny\"\n",
    );
    let metrics = setup.get("/metrics", true);
    assert_eq!(metrics.status, 200, "{}", metrics.text());
    assert_eq!(
        metrics.header("content-type"),
        Some("text/plain; version=0.0.4")
    );
    assert!(metrics.text().contains("llamacpp:prompt_tokens_total"));
    let slots = setup.get("/slots/?model=small&id_slot=0", true);
    assert_eq!(slots.status, 200, "{}", slots.text());
    assert_eq!(slots.json().unwrap()[0]["id"], 0);
    let asked = setup.received("/slots");
    assert_eq!(asked.last().unwrap().target, "/slots?id_slot=0");
    // Aliases are not taken by /props (S-9.11).
    let props = setup.get("/props?model=small", true);
    assert_eq!(error(&props).1, "model_not_found");
    let missing = setup.get("/metrics?model=nope", true);
    assert_eq!(error(&missing).1, "model_not_found");
    // Without the key, nothing is asked (S-3.6).
    let before = setup.received("/metrics").len();
    assert_eq!(setup.get("/metrics", false).status, 401);
    assert_eq!(setup.received("/metrics").len(), before);
    setup.finish();
}
