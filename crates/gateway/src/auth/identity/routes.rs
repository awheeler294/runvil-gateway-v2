//! The identity proof's route (S-3.17): `POST /admin/identity`, for this
//! computer only, needing no key or cookie (decision 619).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::{challenge, proof};
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::json;
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static IDENTITY: Route = Route {
    method: "POST",
    pattern: "/admin/identity",
    access: Access::ThisComputerKeyless,
    scope: Scope::None,
    handler: identity,
    lists_problems: false,
    doc: Operation {
        id: "identify_gateway",
        description: "Proves this is the real Gateway before an app sends it its key: send a random challenge of 16 to 512 characters, and compare proof with HMAC-SHA256 of the challenge's UTF-8 bytes keyed with the Gateway's key, as 64 lower-case hexadecimal digits. \
            A program that does not know the key cannot make the proof. \
            It needs no key or sign-in, only a caller on this computer, and changes nothing. \
            pid and version are as in the discovery file.",
        tag: Tag::Access,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<IdentityRequest>,
            example: include_str!("../examples/identify_gateway-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The proof, with the Gateway's process id and version.",
            content: Content::Json {
                schema: schema::<IdentityAnswer>,
                example: include_str!("../examples/identify_gateway.json"),
            },
        }],
    },
};

/// What `POST /admin/identity` takes.
#[derive(JsonSchema)]
#[schemars(rename = "IdentityRequest")]
#[expect(dead_code, reason = "only its shape is used, for the documentation")]
struct IdentityRequest {
    /// A random challenge of 16 to 512 characters.
    challenge: String,
}

/// The proof.
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "IdentityProof")]
struct IdentityAnswer {
    /// HMAC-SHA256 of the challenge's UTF-8 bytes keyed with the Gateway's
    /// key, as 64 lower-case hexadecimal digits.
    proof: String,
    /// The Gateway's process id, as in the discovery file.
    pid: u32,
    /// The Gateway's version, as in the discovery file.
    version: &'static str,
}

/// `POST /admin/identity`.
fn identity(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, body) = request.into_parts();
        let asked = read_json(&parts, body)
            .await
            .and_then(|bytes| challenge(&bytes));
        let challenge = match asked {
            Ok(challenge) => challenge,
            Err(error) => return error.into_response(),
        };
        let answer = IdentityAnswer {
            proof: proof(gate.key.as_str(), &challenge),
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION"),
        };
        json(
            StatusCode::OK,
            serde_json::to_vec(&answer).unwrap_or_default(),
        )
    })
}
