//! What Google receives: the translated body at its address, the key only
//! as `x-goog-api-key` and only inside the endpoint's place, and nothing
//! before S-16.9's checks pass.

use std::fmt::Write as _;

use gateway_fakes::provider::{self, GeminiConfig, ProviderConfig};
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{PLAIN_PATH, PROVIDER_KEY, STREAM_PATH, Setup, hi, refusal, streamed};

#[test]
fn s16_18_s16_6_s16_11_s16_8_google_receives_its_own_format() {
    let setup = Setup::keyed("s16_18_google_receives", &GeminiConfig::default(), "");
    let body = json!({"model": "google/chat", "messages": [
        {"role": "system", "content": "Be brief."},
        {"role": "user", "content": "hi"}],
        "seed": 5, "cancel_token": "c1", "temperature": 0.5, "stop": "END",
        "tools": [{"type": "function", "function": {"name": "f",
            "parameters": {"type": "object", "additionalProperties": false}}}],
        "tool_choice": "required"});
    let answer = setup.chat(
        &[
            &setup.found.bearer(),
            "X-Caller: mine",
            "x-goog-api-key: caller-key",
        ],
        &body,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let sent = setup.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, PLAIN_PATH);
    assert_eq!(request.header("x-goog-api-key"), Some(PROVIDER_KEY));
    assert_eq!(request.header("x-endpoint"), Some("yes"));
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.header("authorization").is_none());
    assert!(request.header("x-api-key").is_none());
    assert!(request.header("anthropic-version").is_none());
    assert!(request.header("x-caller").is_none());
    assert!(!request.body.contains("gateway-key"));
    assert_eq!(
        request.json().unwrap(),
        json!({"systemInstruction": {"parts": [{"text": "Be brief."}]},
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {"temperature": 0.5, "stopSequences": ["END"]},
            "tools": [{"functionDeclarations": [{"name": "f", "description": "",
                "parameters": {"type": "object"}}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY"}}})
    );
    setup.finish();
}

#[test]
fn s16_18_a_streamed_chat_asks_for_server_sent_events() {
    let setup = Setup::keyed("s16_18_google_stream_address", &GeminiConfig::default(), "");
    let (head, _) = setup.stream(&streamed());
    assert_eq!(head.status, 200);
    let request = &setup.sent()[0];
    assert_eq!(request.target, format!("{STREAM_PATH}?alt=sse"));
    assert_eq!(request.header("x-goog-api-key"), Some(PROVIDER_KEY));
    let body = request.json().unwrap();
    assert!(
        body.get("stream").is_none() && body.get("model").is_none(),
        "{body}"
    );
    setup.finish();
}

#[test]
fn s16_13_without_a_key_no_key_header_is_sent() {
    let setup = Setup::new("s16_13_google_keyless", &GeminiConfig::default(), "", "");
    let answer = setup.chat(&[&setup.found.bearer()], &hi());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let request = &setup.sent()[0];
    assert!(request.header("x-goog-api-key").is_none());
    assert!(request.header("authorization").is_none());
    setup.finish();
}

/// S-16.12: inside the endpoint's place a 307 sends the key, body and
/// query again; once a redirect leaves the place the key and headers stay
/// behind.
#[test]
fn s16_12_the_key_goes_only_inside_the_endpoints_place() {
    let setup = Setup::keyed("s16_12_google_redirects", &GeminiConfig::default(), "");
    let url = setup.provider.as_ref().unwrap().url();
    let moved = |to: String| {
        Rule::new(STREAM_PATH, 307, "")
            .header("Location", &to)
            .times(1)
    };
    setup.provide(vec![
        moved(format!(
            "{url}/v1beta/moved/models/gemini-up-1:streamGenerateContent?alt=sse"
        )),
        moved(format!(
            "{url}/elsewhere/models/x:streamGenerateContent?alt=sse"
        )),
    ]);
    for _ in 0..2 {
        let (head, blocks) = setup.stream(&streamed());
        assert_eq!(head.status, 200);
        assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    }
    let sent = setup.sent();
    assert_eq!(sent.len(), 4);
    let inside = &sent[1];
    assert_eq!(
        inside.target,
        "/v1beta/moved/models/gemini-up-1:streamGenerateContent?alt=sse"
    );
    assert_eq!(inside.method, "POST");
    assert_eq!(inside.header("x-goog-api-key"), Some(PROVIDER_KEY));
    assert_eq!(inside.header("x-endpoint"), Some("yes"));
    assert_eq!(inside.body, sent[0].body);
    let outside = &sent[3];
    assert_eq!(outside.path(), "/elsewhere/models/x:streamGenerateContent");
    assert!(outside.header("x-goog-api-key").is_none());
    assert!(outside.header("x-endpoint").is_none());
    assert!(outside.header("authorization").is_none());
    assert!(!outside.target.contains(PROVIDER_KEY));
    setup.finish();
}

/// Decision G1: the model's name can't change the query or where the key
/// goes.
#[test]
fn s16_18_the_models_name_is_kept_inside_the_path() {
    let lines = format!("api_key = \"{PROVIDER_KEY}\"");
    let odd = Setup::new(
        "s16_18_google_odd_name",
        &GeminiConfig::default(),
        &lines,
        "[[model]]\nname = \"google/odd\"\nupstream = \"tuned/a b?key=x#y\"\ncontext = 1000\n\
         endpoints = [\"google\"]\n",
    );
    let body = json!({"model": "google/odd", "messages": [{"role": "user", "content": "hi"}]});
    let answer = odd.chat(&[&odd.found.bearer()], &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        odd.sent()[0].target,
        "/v1beta/models/tuned/a%20b%3Fkey%3Dx%23y:generateContent"
    );
    odd.finish();
}

#[test]
fn s16_9_checks_come_before_anything_is_sent() {
    let setup = Setup::keyed("s16_9_google_checks", &GeminiConfig::default(), "");
    let answer = setup.chat(
        &[&setup.found.bearer()],
        &json!({"model": "google/chat", "n": 2, "messages": []}),
    );
    assert_eq!(refusal(&answer).2, "unsupported_parameter");
    let keyless = setup.chat(&[], &hi());
    assert_eq!(keyless.status, 401);
    assert!(setup.sent().is_empty());
    setup.finish();
}

/// A name whose dot segments would leave `<base_url>/models/` (plain or
/// percent-encoded dots) is refused before anything is sent, so the key
/// never leaves.
#[test]
fn s16_18_s16_12_a_name_leading_outside_the_models_place_is_refused() {
    // In TOML, `\\` is one backslash.
    let names = [
        "../../admin",
        "./x/../..",
        "%2e%2e/admin",
        "%2E%2E/admin",
        ".%2e/admin",
        "%2e./admin",
        "tuned/..",
        "..\\\\admin",
    ];
    let mut models = String::new();
    for (i, upstream) in names.iter().enumerate() {
        let _ = write!(
            models,
            "[[model]]\nname = \"google/dots{i}\"\nupstream = \"{upstream}\"\n\
             context = 1000\nendpoints = [\"google\"]\n\n"
        );
    }
    let lines = format!("api_key = \"{PROVIDER_KEY}\"");
    let setup = Setup::new(
        "s16_18_google_dots",
        &GeminiConfig::default(),
        &lines,
        &models,
    );
    for (i, name) in names.iter().enumerate() {
        let model = format!("google/dots{i}");
        for stream in [false, true] {
            let body = json!({"model": model, "stream": stream,
                "messages": [{"role": "user", "content": "hi"}]});
            let (status, kind, code, message) =
                refusal(&setup.chat(&[&setup.found.bearer()], &body));
            assert_eq!(
                (status, kind.as_str(), code.as_str()),
                (502, "server_error", "upstream_connect"),
                "{name}: {message}"
            );
            assert!(
                message.starts_with(&format!("could not reach the provider for model {model}: ")),
                "{message}"
            );
            assert!(!message.contains(PROVIDER_KEY));
        }
    }
    assert!(setup.sent().is_empty(), "{:?}", setup.sent());
    setup.finish();
}

/// S-16.12, decision 439: a redirect to another place on this computer (the
/// fake's second port) is refused, plain and streamed, so nothing (no key)
/// reaches it.
#[test]
fn s16_12_a_redirect_to_another_port_never_gets_the_key() {
    let setup = Setup::keyed("s16_12_google_other_port", &GeminiConfig::default(), "");
    let elsewhere = ProviderConfig {
        redirect_elsewhere: true,
        ..ProviderConfig::default()
    };
    provider::write_config(&setup.home.root().join("provider"), &elsewhere).unwrap();
    for body in [hi(), streamed()] {
        let (status, _, code, message) = refusal(&setup.chat(&[&setup.found.bearer()], &body));
        assert_eq!(
            (status, code.as_str()),
            (502, "upstream_connect"),
            "{message}"
        );
        assert!(!message.contains(PROVIDER_KEY));
    }
    let url = setup.provider.as_ref().unwrap().url();
    let first: u16 = url.rsplit(':').next().unwrap().parse().unwrap();
    let sent = setup.sent();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|request| request.port == first), "{sent:?}");
    setup.finish();
}

/// A `base_url` written with a trailing `/` still reaches
/// `<base_url>/models/...` (no double slash), plain and streamed.
#[test]
fn s16_18_a_base_url_ending_in_a_slash_still_reaches_the_model() {
    let slash = format!(
        "[[endpoint]]\nid = \"slash\"\nprotocol = \"gemini\"\n\
         base_url = \"PROVIDER/v1beta/\"\napi_key = \"{PROVIDER_KEY}\"\n\n\
         [[model]]\nname = \"slash/chat\"\nupstream = \"gemini-up-1\"\ncontext = 1000\n\
         endpoints = [\"slash\"]\n\n"
    );
    let setup = Setup::new("s16_18_google_slash", &GeminiConfig::default(), "", &slash);
    let plain = json!({"model": "slash/chat", "messages": [{"role": "user", "content": "hi"}]});
    let answer = setup.chat(&[&setup.found.bearer()], &plain);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let mut body = plain;
    body["stream"] = json!(true);
    let (head, blocks) = setup.stream(&body);
    assert_eq!(head.status, 200);
    assert_eq!(blocks.last().map(String::as_str), Some("data: [DONE]"));
    let sent = setup.sent();
    assert_eq!(sent[0].target, PLAIN_PATH);
    assert_eq!(sent[1].target, format!("{STREAM_PATH}?alt=sse"));
    assert!(
        sent.iter()
            .all(|request| request.header("x-goog-api-key") == Some(PROVIDER_KEY))
    );
    setup.finish();
}
