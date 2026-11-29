//! The route Responses sign up: `POST /v1/responses` (S-4.9).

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
static RESPONSES: Route = Route {
    method: "POST",
    pattern: "/v1/responses",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: responses,
    lists_problems: false,
    doc: Operation {
        id: "create_response",
        description: "Sends a request to a model in OpenAI's Responses shape (the one Codex uses) and gives its response, whole or, with `stream` true, as server-sent events. \
            A local model named in `model` must be loaded and ready; this call never loads one. The whole conversation goes in `input`: earlier responses are not kept. \
            The request and reply are OpenAI's shapes, so only their main fields are described here.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: r#"{"model": "qwen3-8b", "input": "Hello", "store": false}"#,
        }),
        answers: &[
            Answer {
                status: 200,
                description: "The model's response, whole.",
                content: Content::Json {
                    schema: schema::<Map<String, Value>>,
                    example: r#"{"id": "resp_1", "object": "response", "status": "completed", "model": "qwen3-8b", "output": [{"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "Hello."}]}]}"#,
                },
            },
            Answer {
                status: 200,
                description: "The response as server-sent events, when `stream` is true.",
                content: Content::Text {
                    media: "text/event-stream",
                    example: "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Hello.\"}\n\nevent: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\"}}\n\n",
                },
            },
        ],
    },
};

/// `POST /v1/responses` ([`super::answer`], through the request monitor).
fn responses(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(
        async move { crate::chat::monitored(&gate, request, crate::chat::Round::Responses).await },
    )
}
