//! The fake provider's OpenAI routes beside chat: `POST <any>/completions`
//! (not `/chat/completions`) answers a `text_completion`, and
//! `POST <any>/responses` a `response`, each holding the reply's text and
//! the request's `model`; `POST <any>/embeddings` answers one vector of three
//! numbers for each input item; `POST <any>/rerank` answers each document's
//! index and score ([`rerank_results`]) under the provider's own model name. With `"stream": true`: one completion chunk and
//! `data: [DONE]`; or the Responses events `response.created` and
//! `response.completed`, with no `data: [DONE]`, as OpenAI sends them.

use axum::response::Response;
use serde_json::{Value, json};

use crate::http::{answer, embedding_items, json as json_answer};
use crate::rerank::rerank_results;

/// Which route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    /// `<any>/completions`.
    Completions,
    /// `<any>/responses`.
    Responses,
    /// `<any>/embeddings`.
    Embeddings,
    /// `<any>/rerank`.
    Rerank,
}

impl Route {
    /// The route `path` asks for, when it is one of these.
    pub(super) fn of(path: &str) -> Option<Self> {
        if path.ends_with("/embeddings") {
            Some(Self::Embeddings)
        } else if path.ends_with("/rerank") {
            Some(Self::Rerank)
        } else if path.ends_with("/responses") {
            Some(Self::Responses)
        } else if path.ends_with("/completions") && !path.ends_with("/chat/completions") {
            Some(Self::Completions)
        } else {
            None
        }
    }
}

/// The answer on `route` to `body`, with the text `reply`.
pub(super) fn answer_route(route: Route, body: &Value, reply: &str) -> Response {
    let model = body.get("model").cloned().unwrap_or(Value::Null);
    let streamed = body.get("stream") == Some(&Value::Bool(true));
    let stream = |text: String| {
        answer(
            200,
            &[
                ("content-type", "text/event-stream"),
                ("x-provider-own", "1"),
            ],
            text,
        )
    };
    match route {
        Route::Rerank => json_answer(
            200,
            &json!({"model": model, "results": rerank_results(body)}),
        ),
        Route::Embeddings => {
            let items = embedding_items(&body["input"]);
            let data: Vec<Value> = (0..items)
                .map(|index| json!({"object": "embedding", "index": index, "embedding": [0.1, 0.2, 0.3]}))
                .collect();
            json_answer(
                200,
                &json!({"object": "list", "data": data, "model": model}),
            )
        }
        Route::Completions => {
            let completion = json!({"id": "cmpl-fake-1", "object": "text_completion", "created": 1,
                "model": model, "choices": [{"index": 0, "text": reply, "finish_reason": "stop"}]});
            if streamed {
                return stream(format!("data: {completion}\n\ndata: [DONE]\n\n"));
            }
            json_answer(200, &completion)
        }
        Route::Responses => {
            let response = |status: &str, text: &str| {
                json!({"id": "resp_fake-1", "object": "response", "status": status, "model": model,
                    "output": [{"type": "message", "role": "assistant",
                        "content": [{"type": "output_text", "text": text}]}]})
            };
            if streamed {
                let created =
                    json!({"type": "response.created", "response": response("in_progress", "")});
                let done =
                    json!({"type": "response.completed", "response": response("completed", reply)});
                return stream(format!(
                    "event: response.created\ndata: {created}\n\nevent: response.completed\ndata: {done}\n\n"
                ));
            }
            json_answer(200, &response("completed", reply))
        }
    }
}
