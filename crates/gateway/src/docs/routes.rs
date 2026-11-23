//! The route the docs area signs up: `GET /openapi.json` (E-2.1), for any
//! caller with the key or the sign-in cookie.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::openapi::{Document, document};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, now};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static OPENAPI: Route = Route {
    method: "GET",
    pattern: "/openapi.json",
    access: Access::KeyOrCookie,
    handler: openapi,
    lists_problems: false,
    doc: Operation {
        id: "get_openapi_document",
        description: "Gives this OpenAPI 3.1 document: every route the Gateway serves, with its parameters, request body, answers, error envelope, sign-in methods and marks. \
            It is made from the same definitions the Gateway builds its routes from, so it always matches the running Gateway. \
            It changes nothing. \
            Read it to learn which operation to call and how before calling one.",
        tag: Tag::Docs,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The document.",
            content: Content::Json {
                schema: schema::<Document>,
                example: include_str!("examples/get_openapi_document.json"),
            },
        }],
    },
};

/// `GET /openapi.json`: the document, made from every route (E-2.1).
fn openapi(_: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    now(match document(&ROUTES) {
        Ok(made) => json(StatusCode::OK, made.into_bytes()),
        Err(problem) => ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorType::Server,
            "internal_error",
            problem,
        )
        .into_response(),
    })
}
