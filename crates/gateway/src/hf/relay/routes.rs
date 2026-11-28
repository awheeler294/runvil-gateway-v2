//! The relay's routes (S-17.11, S-17.12): `GET` and `HEAD
//! /admin/hf/relay/{tag}/{path}`, this computer only, with the key or the
//! sign-in cookie (C-10.4, S-3.4, S-3.6); the cross-site check covers them
//! (S-3.18). The checks run in this order: the tag (409), the path (400),
//! then the token header (S-17.5's 400); nothing refused is sent.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{ACCEPT, HOST};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use reqwest::{Method, Url};

use super::{link_host, passed_on, path_allowed, target};
use crate::download::hub::{Hub, Unreached};
use crate::hf::{Hf, TOKEN_PARAMETER};
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, piece};
use crate::http::registry::{Access, Credential, Params, ROUTES, Route, Scope};

/// The words for the relay's path (E-2.2).
const RELAY_PATH: &[Parameter] = &[
    piece(
        "tag",
        "This start's tag of the Hugging Face address in use: the last part of `hf_relay` in check_health's answer.",
        "3f2a9c0d41b7",
    ),
    piece(
        "path",
        "The rest of the path, the address on Hugging Face to fetch; it may hold `/`.",
        "api/models/Qwen/Qwen3-8B-GGUF",
    ),
];

/// The route's pieces, in the OpenAPI document.
const DESCRIPTION: &str = "Fetches <path>?<query> from the Hugging Face address in use (Hugging Face or the mirror in hf.base_url) and streams its answer back as it came, any status included, marked X-Runvil-HF-Upstream: 1. \
    The tag is this start's tag of the address; a tag that is not current is 409 hf_address_changed, so reload to learn the new one. \
    It changes nothing on this computer; only Hugging Face's own content headers are passed on, and the answer is cut off after 30 seconds. \
    For searching or a model page, use search_hugging_face or get_hugging_face_model instead.";

/// The request headers it reads beyond sign-in.
const HEADERS: &[Parameter] = &[TOKEN_PARAMETER];

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static RELAY_GET: Route = Route {
    method: "GET",
    pattern: "/admin/hf/relay/{tag}/{*path}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: relay,
    lists_problems: false,
    doc: Operation {
        id: "relay_hugging_face",
        description: DESCRIPTION,
        tag: Tag::Finding,
        marks: Marks::READ,
        path: RELAY_PATH,
        query: &[],
        headers: HEADERS,
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Hugging Face's answer, passed on with its own status and content type.",
            // Whatever Hugging Face sent: JSON, Markdown, a file.
            content: Content::Text {
                media: "*/*",
                example: include_str!("../examples/relay_hugging_face.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static RELAY_HEAD: Route = Route {
    method: "HEAD",
    pattern: "/admin/hf/relay/{tag}/{*path}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: relay,
    lists_problems: false,
    doc: Operation {
        id: "relay_hugging_face_head",
        description: DESCRIPTION,
        tag: Tag::Finding,
        marks: Marks::READ,
        path: RELAY_PATH,
        query: &[],
        headers: HEADERS,
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Hugging Face's answer's head, passed on with its own status.",
            content: Content::Empty,
        }],
    },
};

/// A checked relay request, ready to send.
struct Call {
    hub: Hub,
    method: Method,
    url: Url,
    accept: Vec<HeaderValue>,
    /// `http://<Host>/admin/hf/relay/<tag>`, for `Link`; none without a
    /// plain `Host`.
    link_prefix: Option<String>,
    /// The Hugging Face address's own path.
    base_path: String,
}

/// `GET` or `HEAD /admin/hf/relay/{tag}/{path}` (S-17.11).
#[expect(
    clippy::needless_pass_by_value,
    reason = "the registry's handlers take the state by value"
)]
fn relay(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    // The caller's body is never read, nor sent.
    let (parts, _) = request.into_parts();
    let call = checked(&gate.hf, &parts);
    let limit = gate.hf.relay.limit;
    Box::pin(async move {
        match call {
            Ok(call) => forward(call, limit).await,
            Err(error) => error.into_response(),
        }
    })
}

/// The request to send for `parts`, after S-17.11's checks in order; else
/// the refusal.
fn checked(hf: &Hf, parts: &Parts) -> Result<Call, ApiError> {
    let params = parts.extensions.get::<Params>();
    let piece = |name: &str| {
        params
            .and_then(|params| params.get(name))
            .unwrap_or_default()
    };
    if !hf.relay.is_current(piece("tag")) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            ErrorType::InvalidRequest,
            "hf_address_changed",
            "The Hugging Face address changed. Reload to browse it.",
        ));
    }
    let path = piece("path");
    if !path_allowed(path) {
        return Err(invalid_path());
    }
    let token = hf.token(&parts.headers, parts.extensions.get::<Credential>())?;
    let hub = Hub::with_client(hf.relay.client.clone(), &hf.base_url, token.as_deref());
    let url = target(&hub, path, parts.uri.query()).ok_or_else(invalid_path)?;
    let method = if parts.method.as_str() == "HEAD" {
        Method::HEAD
    } else {
        Method::GET
    };
    let host = parts
        .headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .map(str::to_owned)
        .or_else(|| parts.uri.authority().map(ToString::to_string))
        .filter(|host| link_host(host));
    Ok(Call {
        base_path: Url::parse(hub.base())
            .map_or_else(|_| String::new(), |base| base.path().to_owned()),
        hub,
        method,
        url,
        accept: parts.headers.get_all(ACCEPT).iter().cloned().collect(),
        link_prefix: host.map(|host| format!("http://{host}/admin/hf/relay/{}", hf.relay.tag)),
    })
}

/// 400 `malformed_request`, `Invalid path.` (S-17.11).
fn invalid_path() -> ApiError {
    ApiError::malformed("Invalid path.")
}

/// 502 `upstream_connect` for `kind` (S-17.11).
fn unreached(kind: Unreached) -> Response {
    tracing::warn!(
        "relaying from Hugging Face failed: no answer ({})",
        kind.kind()
    );
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "upstream_connect",
        format!(
            "The Hugging Face address could not be reached ({}).",
            kind.kind()
        ),
    )
    .into_response()
}

/// One message from the task reading Hugging Face's answer.
enum Piece<B> {
    /// The next bytes.
    Bytes(B),
    /// The whole answer has come.
    End,
}

/// Sends `call` and streams Hugging Face's answer back (S-17.12), all of it
/// within `limit`. A task of its own reads the answer, one piece ahead of
/// the caller, and stops at the limit whether or not the caller reads:
/// Hugging Face's connection is then closed and the caller's answer ends
/// in an error, never as a whole one.
async fn forward(call: Call, limit: Duration) -> Response {
    let deadline = tokio::time::Instant::now() + limit;
    let answered = tokio::time::timeout_at(
        deadline,
        call.hub.send_following(call.method, call.url, &call.accept),
    )
    .await;
    let mut upstream = match answered {
        Ok(Ok(upstream)) => upstream,
        Ok(Err(kind)) => return unreached(kind),
        Err(_) => return unreached(Unreached::ReadTimeout),
    };
    let status =
        StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let headers = passed_on(
        upstream.headers(),
        call.link_prefix.as_deref(),
        &call.base_path,
        upstream.url(),
    );
    let (send, receive) = tokio::sync::mpsc::channel(1);
    tokio::spawn(async move {
        let reading = async {
            loop {
                match upstream.chunk().await {
                    Ok(Some(bytes)) => {
                        if send.send(Piece::Bytes(bytes)).await.is_err() {
                            // The caller has gone.
                            return;
                        }
                    }
                    Ok(None) => {
                        let _ = send.send(Piece::End).await;
                        return;
                    }
                    Err(error) => {
                        let kind = Unreached::of(&error).kind();
                        tracing::warn!("a relayed Hugging Face answer was cut off: {kind}");
                        return;
                    }
                }
            }
        };
        if tokio::time::timeout_at(deadline, reading).await.is_err() {
            tracing::warn!(
                "a relayed Hugging Face answer was cut off: no whole answer within {} seconds",
                limit.as_secs()
            );
        }
        // Hugging Face's answer, and its connection, end here.
        drop(upstream);
    });
    let pieces = futures_util::stream::unfold(Some(receive), |receive| async move {
        let mut receive = receive?;
        match receive.recv().await {
            Some(Piece::Bytes(bytes)) => Some((Ok(bytes), Some(receive))),
            Some(Piece::End) => None,
            // Stopped before the end: the caller's answer is cut off.
            None => Some((
                Err(std::io::Error::other("the relayed answer was cut off")),
                None,
            )),
        }
    });
    let mut answer = Response::new(Body::from_stream(pieces));
    *answer.status_mut() = status;
    *answer.headers_mut() = headers;
    answer
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
