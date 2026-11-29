//! The route old-style completions sign up: `POST /v1/completions` (S-4.4).

use std::sync::Arc;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde_json::{Map, Value};

use crate::http::Gate;
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static OLD_COMPLETIONS: Route = Route {
    method: "POST",
    pattern: "/v1/completions",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: old_completions,
    lists_problems: false,
    doc: Operation {
        id: "create_completion",
        description: "Sends a prompt to a model in OpenAI's old-style completions shape and gives the text it writes, whole or, with `stream` true, as server-sent events. \
            A local model named in `model` must be loaded and ready; this call never loads one. Without `max_tokens`, the reply may run to the model's whole context. \
            The request and reply are OpenAI's shapes, so only their main fields are described here.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: r#"{"model": "qwen3-8b", "prompt": "Once upon a time", "max_tokens": 32}"#,
        }),
        answers: &[
            Answer {
                status: 200,
                description: "The text the model wrote, whole.",
                content: Content::Json {
                    schema: schema::<Map<String, Value>>,
                    example: r#"{"id": "cmpl-1", "object": "text_completion", "model": "qwen3-8b", "choices": [{"index": 0, "text": " there was a fox.", "finish_reason": "stop"}]}"#,
                },
            },
            Answer {
                status: 200,
                description: "The text as server-sent events, when `stream` is true.",
                content: Content::Text {
                    media: "text/event-stream",
                    example: "data: {\"id\":\"cmpl-1\",\"object\":\"text_completion\",\"choices\":[{\"index\":0,\"text\":\" there\"}]}\n\ndata: [DONE]\n\n",
                },
            },
        ],
    },
};

/// `POST /v1/completions` ([`super::answer`], through the request monitor).
fn old_completions(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        crate::chat::monitored(&gate, request, crate::chat::Round::Completions).await
    })
}
