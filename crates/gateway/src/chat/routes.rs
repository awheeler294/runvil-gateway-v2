//! The route the chat area signs up: `POST /v1/chat/completions`.

use std::sync::Arc;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use crate::http::Gate;
use serde_json::{Map, Value};

use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static COMPLETIONS: Route = Route {
    method: "POST",
    pattern: "/v1/chat/completions",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: completions,
    lists_problems: false,
    doc: Operation {
        id: "create_chat_completion",
        description: "Sends a chat to a local model in OpenAI's chat completions shape and gives its reply, whole or, with `stream` true, as server-sent events. \
            The model named in `model` must be loaded and ready; this call never loads one, and a model still loading gets a refusal. \
            The request and reply are OpenAI's shapes, cleaned up for the model server, so only their main fields are described here. \
            To load a model first, use load_model.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: include_str!("examples/create_chat_completion-request.json"),
        }),
        answers: &[
            Answer {
                status: 200,
                description: "The model's reply, whole.",
                content: Content::Json {
                    schema: schema::<Map<String, Value>>,
                    example: include_str!("examples/create_chat_completion.json"),
                },
            },
            Answer {
                status: 200,
                description: "The model's reply as server-sent events, when `stream` is true.",
                content: Content::Text {
                    media: "text/event-stream",
                    example: "data: {\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hello.\"}}]}\n\ndata: [DONE]\n\n",
                },
            },
        ],
    },
};

/// `POST /v1/chat/completions`: reads the body and relays it to a model
/// server ([`super::completions`]).
fn completions(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::completions(&gate, request).await })
}
