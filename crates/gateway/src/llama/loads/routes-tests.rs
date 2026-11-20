use axum::http::StatusCode;

use super::{fraction, parse};
use crate::llama::models::{LoadProgress, State};

fn refused(bytes: &[u8], flags: &[&str]) -> serde_json::Value {
    let error = parse(bytes, flags).unwrap_err();
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    error.object()
}

#[test]
fn s10_5_s10_8_a_body_gives_its_model_and_flags_or_the_reason_it_is_refused() {
    let flags = ["reload", "keep_loaded"];
    let (model, values) = parse(
        br#"{"model": "m", "keep_loaded": true, "other": 3}"#,
        &flags,
    )
    .unwrap();
    assert_eq!(model, "m");
    assert_eq!(values, [false, true]);
    for (body, detail) in [
        (&b"{"[..], "EOF while parsing an object at line 1 column 1"),
        (b"[1]", "the body is not a JSON object"),
        (b"{}", "`model` is missing"),
        (br#"{"model": 4}"#, "`model` is not a string"),
    ] {
        let error = refused(body, &flags);
        assert_eq!(error["code"], "malformed_request");
        assert_eq!(error["type"], "invalid_request_error");
        assert_eq!(
            error["message"],
            format!("expected {{\"model\": \"<name>\"}}: {detail}")
        );
    }
    let error = refused(br#"{"model": "m", "reload": "yes"}"#, &flags);
    assert_eq!(error["message"], "`reload` must be true or false");
    let error = refused(br#"{"model": "m", "force": null}"#, &["force"]);
    assert_eq!(error["message"], "`force` must be true or false");
}

#[test]
fn s10_22_the_fraction_is_one_when_ready_else_the_share_loaded_at_most_one() {
    let progress = |state, loaded, total| LoadProgress {
        state,
        error: None,
        loaded,
        total,
    };
    assert_eq!(fraction(&progress(State::Ready, 0, 0)), Some(1.0));
    assert_eq!(fraction(&progress(State::Loading, 1, 4)), Some(0.25));
    assert_eq!(fraction(&progress(State::Loading, 9, 4)), Some(1.0));
    assert_eq!(fraction(&progress(State::Unloaded, 4, 4)), Some(1.0));
    assert_eq!(fraction(&progress(State::Loading, 3, 0)), None);
}
