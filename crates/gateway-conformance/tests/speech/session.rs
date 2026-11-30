//! Live sessions on a running Gateway with the stand-in speech runtime
//! (C-9.1, S-3.18, S-23.1, S-23.7, S-23.10, S-1.24): the real WebSocket
//! handshake with the key and with the page's sign-in, another website
//! refused, the hypothesis event only when asked, the ninth session's bare
//! 429, a stop closing a session with 1001, the Gateway's own failure as
//! the fixed `internal_error`, and an append over 15 MiB answered within
//! the 24 MiB message limit.

use std::time::{Duration, Instant};

use gateway_conformance::RunningGateway;
use gateway_conformance::discovery::Discovery;
use gateway_conformance::http::{post_shutdown, request};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use super::kit::{Kit, Plan, finish, kit, launch, script, wait_for_ready};
use super::live::{
    append, audio, block_on, drain, loud, next_event, next_frame, open, open_keyed, refused, send,
    until, update,
};

/// A Gateway whose speech is ready, as `plan` says.
pub(super) fn ready(test: &str, plan: &Plan) -> (Kit, RunningGateway, Discovery) {
    let kit = kit(test, plan, "speech");
    let (gateway, found) = launch(&kit);
    wait_for_ready(&found);
    (kit, gateway, found)
}

/// The page's sign-in cookie, as `name=value`.
fn cookie(found: &Discovery) -> String {
    let path = format!("/auth?key={}", found.api_key);
    let answer = request(found.port, "GET", &path, &[]).unwrap();
    assert_eq!(answer.status, 302);
    let set = answer.header("set-cookie").unwrap();
    set.split(';').next().unwrap().to_owned()
}

/// Reads frames until the connection closes; the close frame's code.
async fn closed(socket: &mut super::live::Socket) -> Option<CloseCode> {
    loop {
        match next_frame(socket).await {
            Some(Message::Close(frame)) => return frame.map(|frame| frame.code),
            Some(_) => {}
            None => return None,
        }
    }
}

#[test]
fn c9_1_s3_18_s23_1_session_created_comes_first_with_the_key_or_the_sign_in() {
    let (kit, gateway, found) = ready("c9_1_session_created_first", &Plan::default());
    block_on(async {
        // With the key, as Workshop's server opens it.
        let mut socket = open_keyed(&found).await;
        let created = next_event(&mut socket).await;
        assert_eq!(created["type"], "session.created", "{created}");
        assert_eq!(created["session"]["include"], json!([]));
        assert_eq!(
            created["session"]["audio"]["input"]["transcription"],
            json!({"model": "realtime-transcribe", "prompt": ""})
        );
        // With the page's sign-in, from the Gateway's own address.
        let own = format!("http://127.0.0.1:{}", found.port);
        let cookie = cookie(&found);
        let headers = [
            ("cookie", cookie.as_str()),
            ("origin", own.as_str()),
            ("sec-fetch-site", "same-origin"),
        ];
        let mut page = open(&found, &headers).await.unwrap();
        assert_eq!(next_event(&mut page).await["type"], "session.created");
        // Neither: 401.
        let (status, _) = refused(open(&found, &[]).await.unwrap_err());
        assert_eq!(status, 401);
        // Another website, even with the key (S-3.18).
        let bearer = format!("Bearer {}", found.api_key);
        for origin in ["http://evil.example", "null"] {
            let error = open(&found, &[("authorization", &bearer), ("origin", origin)])
                .await
                .unwrap_err();
            let (status, body) = refused(error);
            assert_eq!(status, 403, "{origin}");
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["error"]["code"], "origin_not_allowed", "{body}");
        }
        // Another website with the page's sign-in and no key.
        let headers = [
            ("cookie", cookie.as_str()),
            ("origin", "http://evil.example"),
            ("sec-fetch-site", "cross-site"),
        ];
        let (status, body) = refused(open(&found, &headers).await.unwrap_err());
        assert_eq!(status, 403);
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], "origin_not_allowed", "{body}");
        // The Gateway's own address named `localhost`: S-3.18 compares the
        // origin with the request's own Host, so a page at
        // http://localhost:<port> reaching the Gateway as localhost is let in.
        let local_host = format!("localhost:{}", found.port);
        let local_origin = format!("http://{local_host}");
        let headers = [
            ("host", local_host.as_str()),
            ("origin", local_origin.as_str()),
            ("authorization", bearer.as_str()),
        ];
        let mut local = open(&found, &headers).await.unwrap();
        assert_eq!(next_event(&mut local).await["type"], "session.created");
    });
    finish(kit, gateway);
}

#[test]
fn s23_1_the_hypothesis_event_comes_only_when_the_session_asks() {
    let plan = Plan {
        fast: script(&["ask", "not", "what"]),
        ..Plan::default()
    };
    let (kit, gateway, found) = ready("s23_1_hypothesis_only_when_asked", &plan);
    block_on(async {
        let hypothesis = "conversation.item.input_audio_transcription.hypothesis";
        // Asked: the event comes.
        let mut socket = open_keyed(&found).await;
        next_event(&mut socket).await;
        update(&mut socket, true).await;
        append(&mut socket, &loud(2_000)).await;
        until(&mut socket, hypothesis).await;
        // Not asked: none, through the interim passes, the item's commit
        // and its completion, and a quiet second after.
        let mut socket = open_keyed(&found).await;
        next_event(&mut socket).await;
        update(&mut socket, false).await;
        append(&mut socket, &loud(2_000)).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        send(&mut socket, &json!({"type": "input_audio_buffer.commit"})).await;
        let (_, mut events) = until(
            &mut socket,
            "conversation.item.input_audio_transcription.completed",
        )
        .await;
        events.extend(drain(&mut socket, Duration::from_secs(1)).await);
        assert!(
            events.iter().all(|event| event["type"] != hypothesis),
            "{events:#?}"
        );
    });
    finish(kit, gateway);
}

#[test]
fn s23_7_s23_1_a_ninth_session_gets_a_bare_429_and_a_place_frees_when_one_closes() {
    let (kit, gateway, found) = ready("s23_7_a_ninth_session_gets_429", &Plan::default());
    block_on(async {
        let mut open_sessions = Vec::new();
        for _ in 0..8 {
            let mut socket = open_keyed(&found).await;
            next_event(&mut socket).await;
            open_sessions.push(socket);
        }
        let bearer = format!("Bearer {}", found.api_key);
        let (status, body) = refused(
            open(&found, &[("authorization", &bearer)])
                .await
                .unwrap_err(),
        );
        assert_eq!(status, 429);
        assert!(body.is_empty(), "{body:?}");

        let mut closing = open_sessions.pop().unwrap();
        closing.close(None).await.unwrap();
        let started = Instant::now();
        let mut replacement = loop {
            match open(&found, &[("authorization", &bearer)]).await {
                Ok(socket) => break socket,
                Err(error) => {
                    assert_eq!(refused(error).0, 429);
                    assert!(
                        started.elapsed() < Duration::from_secs(10),
                        "no place freed"
                    );
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            }
        };
        assert_eq!(
            next_event(&mut replacement).await["type"],
            "session.created"
        );
    });
    finish(kit, gateway);
}

#[test]
fn s1_24_a_stop_closes_an_open_session_within_10_seconds() {
    let (kit, gateway, found) = ready("s1_24_a_stop_closes_a_session", &Plan::default());
    block_on(async {
        let mut socket = open_keyed(&found).await;
        next_event(&mut socket).await;
        append(&mut socket, &loud(1_000)).await;
        let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
        assert_eq!(answer.status, 202);
        let started = Instant::now();
        assert_eq!(closed(&mut socket).await, Some(CloseCode::Away));
        assert!(started.elapsed() < Duration::from_secs(10));
    });
    gateway.wait(Duration::from_secs(20)).unwrap();
    kit.hf.stop().unwrap();
    kit.home.remove().unwrap();
}

/// A failed interim pass is a failure not tied to one item: the fixed
/// `internal_error`, and the session goes on (S-23.10). (The close with
/// 1011, for a session the Gateway cannot continue, has an inside test:
/// nothing from outside reaches it.)
#[test]
fn s23_10_a_failure_of_the_gateways_own_is_the_fixed_internal_error() {
    let plan = Plan {
        fast: json!({"words": ["ask"], "fail": "the fast pass fails"})
            .to_string()
            .into_bytes(),
        ..Plan::default()
    };
    let (kit, gateway, found) = ready("s23_10_internal_error", &plan);
    block_on(async {
        let mut socket = open_keyed(&found).await;
        next_event(&mut socket).await;
        append(&mut socket, &loud(1_000)).await;
        let (error, _) = until(&mut socket, "error").await;
        assert_eq!(
            error["error"],
            json!({"type": "server_error", "code": "internal_error", "message": "Transcription failed"})
        );
        update(&mut socket, false).await;
    });
    finish(kit, gateway);
}

#[test]
fn s23_10_an_append_over_15_mib_gets_its_error_and_the_session_goes_on() {
    let (kit, gateway, found) = ready("s23_10_append_over_15_mib", &Plan::default());
    block_on(async {
        let mut socket = open_keyed(&found).await;
        next_event(&mut socket).await;
        // One sample over 15 MiB: about 21 MB as text, under the 24 MiB
        // message limit.
        let over = audio(&vec![0; 15 * 1024 * 1024 / 2 + 1]);
        let event = json!({"type": "input_audio_buffer.append", "audio": over, "event_id": "big"});
        send(&mut socket, &event).await;
        let (error, _) = until(&mut socket, "error").await;
        assert_eq!(
            error["error"],
            json!({
                "type": "invalid_request_error",
                "code": "audio_append_too_large",
                "message": "Decoded audio exceeds the 15 MiB append limit",
                "param": "audio",
                "event_id": "big"
            })
        );
        update(&mut socket, false).await;
    });
    finish(kit, gateway);
}
