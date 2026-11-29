//! OpenAI Responses from outside (S-4.9, S-5.5, S-5.6, S-8.2, S-8.5 to
//! S-8.7): the request is checked before anything is loaded and passed on
//! to the model server's own `/v1/responses`; a stream ends well at its
//! `response.completed` (the conductor's ruling); an early stream's error
//! is `response.failed`. The fake llama-server's `/v1/responses` answers in
//! the Responses shape and, like OpenAI's, ends its stream at
//! `response.completed` with no `data: [DONE]`.

use gateway_fakes::llama::{BackendError, Control, Hold, Reply, Start};
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/responses";

fn with_reply(reply: Reply) -> Control {
    Control::every_start(Start {
        reply,
        ..Start::default()
    })
}

/// Each event of `text`: its name (empty when none) and its data.
fn events(text: &str) -> Vec<(String, Value)> {
    text.split("\n\n")
        .filter_map(|event| {
            let name = event
                .lines()
                .find_map(|line| line.strip_prefix("event: "))
                .unwrap_or_default();
            let data = event.lines().find_map(|line| line.strip_prefix("data: "))?;
            let data = serde_json::from_str(data).unwrap_or_else(|_| json!(data));
            Some((name.to_owned(), data))
        })
        .collect()
}

#[test]
fn s4_9_a_response_is_passed_on_plain_and_streamed() {
    let setup = Setup::new(
        "s4_9_a_response_is_passed_on_plain_and_streamed",
        &with_reply(Reply {
            content: "One two".to_owned(),
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let body =
        json!({"input": "Hi", "store": "no", "cancel_token": "t", "instructions": "Be brief."});
    let answer = setup.post_whole(ROUTE, &body.to_string(), false);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply = answer.json().unwrap();
    assert_eq!(reply["object"], "response");
    assert_eq!(reply["output"][0]["content"][0]["text"], "One two");
    let sent = setup.received(ROUTE);
    assert_eq!(
        sent[0].json().unwrap(),
        json!({"input": "Hi", "store": "no", "instructions": "Be brief.", "model": NAME})
    );
    let body = json!({"model": NAME, "input": [{"role": "user", "content": "Hi"}], "stream": true});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let got = events(&answer.text());
    assert_eq!(got.first().unwrap().0, "response.created");
    assert_eq!(
        got.last().unwrap().0,
        "response.completed",
        "{}",
        answer.text()
    );
    // Ended at `response.completed`: no error event added.
    assert!(
        got.iter().all(|(_, data)| data.get("error").is_none()),
        "{}",
        answer.text()
    );
    setup.finish();
}

#[test]
fn s4_9_s8_7_a_response_stream_ending_without_its_end_gets_the_error_event() {
    let setup = Setup::new(
        "s4_9_s8_7_a_response_stream_ending_without_its_end_gets_the_error_event",
        &with_reply(Reply {
            end_without_done: true,
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let body = json!({"input": "Hi", "stream": true});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    let got = events(&answer.text());
    let (_, last) = got.last().unwrap();
    assert_eq!(
        last["error"]["code"],
        "upstream_transport",
        "{}",
        answer.text()
    );
    setup.finish();
}

#[test]
fn s4_9_s8_2_s8_5_an_early_stream_s_error_is_response_failed() {
    let setup = Setup::new(
        "s4_9_s8_2_s8_5_an_early_stream_s_error_is_response_failed",
        &with_reply(Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        }),
        &[NAME],
        "[timeouts]\nkeepalive_seconds = 1\nfirst_token_seconds = 2\n",
    );
    let answer = setup.post_whole(
        ROUTE,
        &json!({"input": "Hi", "stream": true}).to_string(),
        true,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let text = answer.text();
    assert!(text.starts_with(": keep-alive\n\n"), "{text}");
    assert!(!text.contains("[DONE]"), "{text}");
    let got = events(&text);
    assert_eq!(
        got,
        vec![(
            "response.failed".to_owned(),
            json!({"type": "response.failed", "response": {"status": "failed",
                "error": {"code": "first_token_timeout", "message": "no reply within 2 s"}}})
        )]
    );
    setup.finish();
}

#[test]
fn s4_9_s8_8_the_model_server_s_own_error_keeps_its_status() {
    let setup = Setup::new(
        "s4_9_s8_8_the_model_server_s_own_error_keeps_its_status",
        &with_reply(Reply {
            error: Some(BackendError::new(400, "invalid_request_error", "bad input")),
            ..Reply::default()
        }),
        &[NAME],
        "",
    );
    let answer = setup.post_whole(ROUTE, &json!({"input": "Hi"}).to_string(), true);
    assert_eq!(
        error(&answer),
        (
            400,
            "upstream_client_error".to_owned(),
            "bad input".to_owned()
        )
    );
    setup.finish();
}

#[test]
fn s5_5_s5_6_broken_responses_are_refused_before_anything_is_sent() {
    let setup = Setup::new(
        "s5_5_s5_6_broken_responses_are_refused_before_anything_is_sent",
        &Control::default(),
        &[NAME],
        "",
    );
    let cases = [
        (
            json!({"input": 5}),
            "malformed_request",
            "input: must be a string or a list of input items",
            Some("input"),
        ),
        (
            json!({"input": "Hi", "max_output_tokens": 2.5}),
            "malformed_request",
            "max_output_tokens: must be a whole number, not a fraction",
            Some("max_output_tokens"),
        ),
        (
            json!({"input": "Hi", "max_output_tokens": "0"}),
            "malformed_request",
            "max_output_tokens: must be at least 1",
            Some("max_output_tokens"),
        ),
        (
            json!({"input": "Hi", "stream": "maybe"}),
            "malformed_request",
            "stream: must be true or false",
            Some("stream"),
        ),
        (
            json!({"input": "Hi", "previous_response_id": "resp_1"}),
            "unsupported_parameter",
            "'previous_response_id' is not supported. Send the full conversation history in 'input'.",
            Some("previous_response_id"),
        ),
        (json!({}), "malformed_request", "No input provided.", None),
        (
            json!({"input": [{"role": "system", "content": "Be brief."}]}),
            "malformed_request",
            "At least one non-system message is required.",
            None,
        ),
    ];
    for (body, code, message, param) in cases {
        let answer = setup.post_whole(ROUTE, &body.to_string(), true);
        assert_eq!(
            error(&answer),
            (400, code.to_owned(), message.to_owned()),
            "{body}"
        );
        assert_eq!(
            answer.json().unwrap()["error"]["param"].as_str(),
            param,
            "{body}"
        );
    }
    assert!(setup.received(ROUTE).is_empty());
    setup.finish();
}
