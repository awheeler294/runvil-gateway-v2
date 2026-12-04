//! The route embeddings sign up: `POST /v1/embeddings` (S-15.31).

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
static EMBEDDINGS: Route = Route {
    method: "POST",
    pattern: "/v1/embeddings",
    access: Access::KeyOrCookie,
    // A model request: a read key may make it (E-1.18).
    scope: Scope::Read,
    handler: embeddings,
    lists_problems: false,
    doc: Operation {
        id: "create_embeddings",
        description: "Turns text into vectors in OpenAI's embeddings shape. Only models that make embeddings answer: name one in `model`, or leave it out for the first loaded embedding model. \
            `input` is a text, a list of texts or token lists; `encoding_format` is `float` (the default) or `base64`; `dimensions`, when given, must be the width the model makes. \
            Needs the key or the sign-in cookie.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: r#"{"model": "bge-small-en-v1.5", "input": ["first text", "second text"]}"#,
        }),
        answers: &[Answer {
            status: 200,
            description: "One vector for each input, in order.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: r#"{"object": "list", "model": "bge-small-en-v1.5", "data": [{"object": "embedding", "index": 0, "embedding": [0.01, -0.02, 0.03]}], "usage": {"prompt_tokens": 2, "total_tokens": 2}}"#,
            },
        }],
    },
};

/// `POST /v1/embeddings` ([`super::handle`]).
fn embeddings(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::handle(&gate, request).await })
}
