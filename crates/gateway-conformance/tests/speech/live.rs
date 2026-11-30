//! What the live-session tests share: opening the live connection as
//! Workshop does (C-9.1), sending client events and reading server events,
//! base64 PCM16 audio, and checking an event has exactly the keys of
//! Workshop's example of its type (C-9.3).

use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use gateway_conformance::discovery::Discovery;
use serde_json::{Map, Value};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub(super) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// How long a test waits for one server event.
pub(super) const EVENT_WAIT: Duration = Duration::from_secs(20);

/// The route with the one query it takes.
pub(super) const ROUTE: &str = "/v1/realtime?intent=transcription";

/// Runs `future` on a runtime of its own.
pub(super) fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// Opens the live connection with `headers` (name, value).
pub(super) async fn open(
    found: &Discovery,
    headers: &[(&str, &str)],
) -> Result<Socket, tungstenite::Error> {
    let url = format!("ws://127.0.0.1:{}{ROUTE}", found.port);
    let mut request = url.into_client_request()?;
    for (name, value) in headers {
        request.headers_mut().insert(
            HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_str(value).unwrap(),
        );
    }
    let (socket, _) = tokio_tungstenite::connect_async(request).await?;
    Ok(socket)
}

/// Opens the live connection with the key, as Workshop does.
pub(super) async fn open_keyed(found: &Discovery) -> Socket {
    let bearer = format!("Bearer {}", found.api_key);
    open(found, &[("authorization", &bearer)]).await.unwrap()
}

/// The status a refused upgrade answered, and its body.
pub(super) fn refused(error: tungstenite::Error) -> (u16, Vec<u8>) {
    match error {
        tungstenite::Error::Http(response) => {
            let status = response.status().as_u16();
            (status, response.into_body().unwrap_or_default())
        }
        other => panic!("not an HTTP refusal: {other}"),
    }
}

/// The next frame, within [`EVENT_WAIT`]; `None` once the connection ends.
pub(super) async fn next_frame(socket: &mut Socket) -> Option<Message> {
    tokio::time::timeout(EVENT_WAIT, socket.next())
        .await
        .expect("a frame within the wait")
        .and_then(Result::ok)
}

/// The next server event, every one checked for its exact keys.
pub(super) async fn next_event(socket: &mut Socket) -> Value {
    loop {
        match next_frame(socket).await {
            Some(Message::Text(text)) => {
                let event: Value = serde_json::from_str(text.as_str()).unwrap();
                assert_exact_keys(&event);
                return event;
            }
            Some(Message::Ping(_) | Message::Pong(_)) => {}
            other => panic!("a server event, not {other:?}"),
        }
    }
}

/// Reads events until one of type `kind`, all within [`EVENT_WAIT`]; it
/// and the events before it.
pub(super) async fn until(socket: &mut Socket, kind: &str) -> (Value, Vec<Value>) {
    let mut before = Vec::new();
    let found = tokio::time::timeout(EVENT_WAIT, async {
        loop {
            let event = next_event(socket).await;
            if event["type"] == kind {
                return event;
            }
            before.push(event);
        }
    })
    .await;
    let event =
        found.unwrap_or_else(|_| panic!("no {kind} within the wait; before it: {before:#?}"));
    (event, before)
}

/// The events that arrive within `quiet` of each other, until none does.
pub(super) async fn drain(socket: &mut Socket, quiet: Duration) -> Vec<Value> {
    let mut events = Vec::new();
    while let Ok(Some(Ok(Message::Text(text)))) = tokio::time::timeout(quiet, socket.next()).await {
        let event: Value = serde_json::from_str(text.as_str()).unwrap();
        assert_exact_keys(&event);
        events.push(event);
    }
    events
}

pub(super) async fn send(socket: &mut Socket, event: &Value) {
    socket
        .send(Message::Text(event.to_string().into()))
        .await
        .unwrap();
}

/// Sends `input_audio_buffer.append` with `audio`.
pub(super) async fn append(socket: &mut Socket, audio: &str) {
    let event = serde_json::json!({"type": "input_audio_buffer.append", "audio": audio});
    send(socket, &event).await;
}

/// Asks for the hypothesis event (or not) with `prompt`.
pub(super) async fn update(socket: &mut Socket, hypothesis: bool) {
    let include: &[&str] = if hypothesis {
        &["item.input_audio_transcription.hypothesis"]
    } else {
        &[]
    };
    let event = serde_json::json!({
        "type": "session.update",
        "session": {"type": "transcription", "include": include}
    });
    send(socket, &event).await;
    until(socket, "session.updated").await;
}

/// `samples` of 24 kHz PCM16 as base64.
pub(super) fn audio(samples: &[i16]) -> String {
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// `millis` of loud audio.
pub(super) fn loud(millis: usize) -> String {
    audio(&vec![16_384; millis * 24])
}

/// `millis` of silence.
pub(super) fn silent(millis: usize) -> String {
    audio(&vec![0; millis * 24])
}

/// Workshop's example of each server event (`server-events.json`).
fn examples() -> &'static Map<String, Value> {
    static EXAMPLES: OnceLock<Map<String, Value>> = OnceLock::new();
    EXAMPLES.get_or_init(|| {
        let text = include_str!("fixtures/realtime/server-events.json");
        let all: Map<String, Value> = serde_json::from_str(text).unwrap();
        all.into_values()
            .filter_map(|example| Some((example["type"].as_str()?.to_owned(), example)))
            .collect()
    })
}

/// Asserts `event` has exactly the keys C-9.3 lists for its type: those of
/// Workshop's example, at every level; an `error`'s `error` has `type`,
/// `code` and `message`, and may have `param` and `event_id`.
pub(super) fn assert_exact_keys(event: &Value) {
    let kind = event["type"].as_str().expect("every event has a type");
    if kind == "error" {
        assert_eq!(keys(event), ["error", "event_id", "type"], "{event}");
        let error = keys(&event["error"]);
        for key in ["code", "message", "type"] {
            assert!(error.contains(&key.to_owned()), "{event}");
        }
        for key in &error {
            let allowed = ["code", "event_id", "message", "param", "type"];
            assert!(allowed.contains(&key.as_str()), "{event}");
        }
        return;
    }
    let example = examples()
        .get(kind)
        .unwrap_or_else(|| panic!("an event Workshop knows: {event}"));
    assert_same_shape(example, event, kind);
    if kind == "conversation.item.input_audio_transcription.hypothesis" {
        let text = |name: &str| event[name].as_str().unwrap().to_owned();
        assert_eq!(
            text("transcript"),
            text("finalized") + &text("agreed") + &text("tentative"),
            "{event}"
        );
        assert!(event["audio_start_ms"].as_u64() <= event["audio_end_ms"].as_u64());
    }
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .map_or_else(Vec::new, |object| object.keys().cloned().collect());
    keys.sort();
    keys
}

/// A value's JSON kind.
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Asserts `event` has the shape of `example` at `at`: the same keys and
/// the same JSON kind at every level, every array element like the
/// example's first. `previous_item_id` is a string or null (C-9.3), as is
/// a failed item's `param` (Workshop's own files have both), and `include`
/// holds only the hypothesis extension.
fn assert_same_shape(example: &Value, event: &Value, at: &str) {
    let either = (at.ends_with(".previous_item_id") || at.ends_with(".error.param"))
        && matches!(event, Value::Null | Value::String(_));
    assert!(
        either || kind(example) == kind(event),
        "{at}: {} where Workshop's example has {}",
        kind(event),
        kind(example)
    );
    match (example, event) {
        (Value::Object(want), Value::Object(got)) => {
            assert_eq!(keys(example), keys(event), "{at}: {event}");
            for (key, value) in want {
                assert_same_shape(value, &got[key], &format!("{at}.{key}"));
            }
        }
        (Value::Array(want), Value::Array(got)) => {
            for item in got {
                match want.first() {
                    Some(want) => assert_same_shape(want, item, at),
                    None => assert_eq!(
                        item, "item.input_audio_transcription.hypothesis",
                        "{at}: {event}"
                    ),
                }
            }
        }
        _ => {}
    }
}
