//! The routes Anthropic Messages sign up: `POST /v1/messages` (S-4.6) and
//! `POST /v1/messages/count_tokens` (S-4.7).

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

/// The route's path.
pub(in crate::chat) const PATH: &str = "/v1/messages";

/// The token count's path.
pub(in crate::chat) const COUNT_PATH: &str = "/v1/messages/count_tokens";

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MESSAGES: Route = Route {
    method: "POST",
    pattern: "/v1/messages",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: messages,
    lists_problems: false,
    doc: Operation {
        id: "create_message",
        description: "Sends a request to a model in Anthropic's Messages shape (the one Claude Code uses) and gives its message, whole or, with `stream` true, as server-sent events. \
            A local model named in `model` must be loaded and ready; this call never loads one. Errors come in Anthropic's shape. \
            The request and reply are Anthropic's shapes, so only their main fields are described here.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: r#"{"model": "qwen3-8b", "max_tokens": 256, "messages": [{"role": "user", "content": "Hello"}]}"#,
        }),
        answers: &[
            Answer {
                status: 200,
                description: "The model's message, whole.",
                content: Content::Json {
                    schema: schema::<Map<String, Value>>,
                    example: r#"{"id": "msg_1", "type": "message", "role": "assistant", "model": "qwen3-8b", "content": [{"type": "text", "text": "Hello."}], "stop_reason": "end_turn"}"#,
                },
            },
            Answer {
                status: 200,
                description: "The message as server-sent events, when `stream` is true.",
                content: Content::Text {
                    media: "text/event-stream",
                    example: "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello.\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
                },
            },
        ],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static COUNT_TOKENS: Route = Route {
    method: "POST",
    pattern: "/v1/messages/count_tokens",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: count_tokens,
    lists_problems: false,
    doc: Operation {
        id: "count_message_tokens",
        description: "Counts the input tokens an Anthropic Messages request would use, with the model's own counting. \
            A local model named in `model` must be loaded and ready; this call never loads one, and picture links are never fetched. It changes nothing.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: r#"{"model": "qwen3-8b", "messages": [{"role": "user", "content": "Hello"}]}"#,
        }),
        answers: &[Answer {
            status: 200,
            description: "The number of input tokens.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: r#"{"input_tokens": 9}"#,
            },
        }],
    },
};

/// `POST /v1/messages` ([`super::answer`], through the request monitor).
fn messages(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(
        async move { crate::chat::monitored(&gate, request, crate::chat::Round::Messages).await },
    )
}

/// `POST /v1/messages/count_tokens` ([`super::count_tokens`]).
fn count_tokens(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::count_tokens(&gate, request).await })
}
