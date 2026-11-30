//! Failures: a body that breaks off or is not JSON, and Google's own error
//! answers.

use gateway_fakes::provider::GeminiConfig;
use gateway_fakes::rule::Rule;
use serde_json::json;

use super::setup::{PLAIN_PATH, PROVIDER_KEY, STREAM_PATH, Setup, data, hi, refusal, streamed};

#[test]
fn s8_7_s16_20_c4_3_a_stream_that_breaks_off_ends_with_upstream_transport() {
    let config = GeminiConfig {
        text: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
        break_after: Some(2),
        ..GeminiConfig::default()
    };
    let setup = Setup::keyed("s8_7_google_breaks", &config, "");
    let (_, blocks) = setup.stream(&streamed());
    let error = data(blocks.last().unwrap());
    assert_eq!(error["error"]["type"], "server_error");
    assert_eq!(error["error"]["code"], "upstream_transport");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("could not reach the provider for model google/chat: "),
        "{message}"
    );
    assert!(blocks.iter().all(|block| block != "data: [DONE]"));
    setup.finish();
}

#[test]
fn s16_21_a_plain_reply_that_breaks_off_or_is_not_json_is_502() {
    let config = GeminiConfig {
        piece_bytes: 10,
        break_after: Some(2),
        ..GeminiConfig::default()
    };
    let setup = Setup::keyed("s16_21_google_plain_breaks", &config, "");
    let (status, kind, code, message) = refusal(&setup.chat(&[&setup.found.bearer()], &hi()));
    assert_eq!(
        (status, kind.as_str(), code.as_str()),
        (502, "server_error", "upstream_transport"),
        "{message}"
    );
    assert!(message.starts_with("could not reach the provider for model google/chat: "));
    setup.answer(&GeminiConfig {
        not_json: true,
        ..GeminiConfig::default()
    });
    let (status, _, code, message) = refusal(&setup.chat(&[&setup.found.bearer()], &hi()));
    assert_eq!(
        (status, code.as_str()),
        (502, "upstream_protocol"),
        "{message}"
    );
    assert!(
        message.starts_with("could not read the reply from the provider for model google/chat: "),
        "{message}"
    );
    setup.finish();
}

#[test]
fn s16_21_s8_31_c4_4_googles_error_answers_keep_status_words_and_wait() {
    let setup = Setup::keyed("s16_21_google_errors", &GeminiConfig::default(), "");
    let error = |code: u16, status: &str, message: &str| {
        json!({"error": {"code": code, "message": message, "status": status}}).to_string()
    };
    setup.provide(vec![
        Rule::new(
            PLAIN_PATH,
            429,
            &error(
                429,
                "RESOURCE_EXHAUSTED",
                "Resource has been exhausted (e.g. check quota).",
            ),
        )
        .header("Retry-After", "30")
        .header("content-type", "application/json")
        .times(1),
        Rule::new(
            STREAM_PATH,
            503,
            &error(
                503,
                "UNAVAILABLE",
                "The model is overloaded. Please try again later.",
            ),
        )
        .times(1),
        Rule::new(
            PLAIN_PATH,
            400,
            &error(
                400,
                "INVALID_ARGUMENT",
                "The input token count exceeds the maximum.",
            ),
        )
        .times(1),
        Rule::new(
            PLAIN_PATH,
            403,
            &error(403, "PERMISSION_DENIED", "API key not valid."),
        )
        .times(1),
    ]);
    let bearer = setup.found.bearer();
    let limited = setup.chat(&[&bearer], &hi());
    assert_eq!(limited.header("retry-after"), Some("30"));
    assert_eq!(
        refusal(&limited),
        (
            429,
            "rate_limit_error".into(),
            "upstream_rate_limited".into(),
            "Resource has been exhausted (e.g. check quota).".into()
        )
    );
    // A streamed chat refused before its stream gets the same JSON answer.
    assert_eq!(
        refusal(&setup.chat(&[&bearer], &streamed())),
        (
            503,
            "server_error".into(),
            "upstream_error".into(),
            "The model is overloaded. Please try again later.".into()
        )
    );
    assert_eq!(
        refusal(&setup.chat(&[&bearer], &hi())),
        (
            400,
            "invalid_request_error".into(),
            "upstream_client_error".into(),
            "The input token count exceeds the maximum.".into()
        )
    );
    let refused = setup.chat(&[&bearer], &hi());
    assert_eq!(refusal(&refused).1, "authentication_error");
    assert!(refused.header("www-authenticate").is_none());
    setup.finish();
}

/// S-3.15, S-16.21: the caller's error texts never carry the key, whether
/// the provider can't be reached or answers with a body that is not JSON.
#[test]
fn s3_15_s16_21_error_texts_never_carry_the_key() {
    // A port nothing listens on.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dead = format!(
        "[[endpoint]]\nid = \"dead\"\nprotocol = \"gemini\"\n\
         base_url = \"http://127.0.0.1:{port}/v1beta\"\napi_key = \"{PROVIDER_KEY}\"\n\n\
         [[model]]\nname = \"dead/chat\"\nupstream = \"gemini-up-1\"\ncontext = 1000\n\
         endpoints = [\"dead\"]\n\n"
    );
    let not_json = GeminiConfig {
        not_json: true,
        ..GeminiConfig::default()
    };
    let setup = Setup::keyed("s3_15_google_error_texts", &not_json, &dead);
    let bearer = setup.found.bearer();
    let cases = [
        ("dead/chat", false, "upstream_connect"),
        ("dead/chat", true, "upstream_connect"),
        ("google/chat", false, "upstream_protocol"),
    ];
    for (model, stream, code) in cases {
        let body = json!({"model": model, "stream": stream,
            "messages": [{"role": "user", "content": "hi"}]});
        let answer = setup.chat(&[&bearer], &body);
        assert_eq!(
            refusal(&answer).2,
            code,
            "{model} {stream}: {}",
            answer.text()
        );
        assert!(!answer.text().contains(PROVIDER_KEY), "{}", answer.text());
        assert!(!answer.text().contains("AIza"), "{}", answer.text());
    }
    setup.finish();
}
