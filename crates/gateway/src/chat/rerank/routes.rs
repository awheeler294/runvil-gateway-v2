//! The route rerank signs up: `POST /v1/rerank` (S-15.43).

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
static RERANK: Route = Route {
    method: "POST",
    pattern: "/v1/rerank",
    access: Access::KeyOrCookie,
    // A model request: a read key may make it (E-1.18).
    scope: Scope::Read,
    handler: rerank,
    lists_problems: false,
    doc: Operation {
        id: "create_rerank",
        description: "Scores documents against a query in the rerank shape of llama-server, Jina and Cohere. Only models of kind `classifier` answer. \
            `model`, `query` and `documents` (a list of texts) are needed; `top_n`, when given, is a whole number from 0 up. Other fields go to the model unchanged. \
            Needs the key or the sign-in cookie.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: r#"{"model": "bge-reranker-v2-m3", "query": "which is a fruit?", "documents": ["a car", "an apple", "a road"], "top_n": 2}"#,
        }),
        answers: &[Answer {
            status: 200,
            description: "The results, each with its document's `index` and `relevance_score`, as the model server ordered them.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: r#"{"model": "bge-reranker-v2-m3", "results": [{"index": 1, "relevance_score": 0.97}, {"index": 0, "relevance_score": 0.02}], "usage": {"prompt_tokens": 20, "total_tokens": 20}}"#,
            },
        }],
    },
};

/// `POST /v1/rerank` ([`super::handle`]).
fn rerank(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::handle(&gate, request).await })
}
