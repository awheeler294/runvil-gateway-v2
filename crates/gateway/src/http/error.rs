//! Answers: the error envelope (C-11.1) and the bare refusals, each with a
//! `Content-Length` header and never chunked (C-2.2).

use axum::body::Body;
use axum::http::header::{ALLOW, CONTENT_LENGTH, CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use serde::Serialize;

/// The error types of the envelope (C-11.1) the Gateway uses so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ErrorType {
    /// A missing or wrong key.
    AuthenticationError,
    /// A request the Gateway cannot serve as asked.
    InvalidRequestError,
}

/// A failure answered with the error envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApiError {
    status: StatusCode,
    kind: ErrorType,
    code: &'static str,
    message: String,
}

/// The envelope's inner object, in the contract's order.
#[derive(Serialize)]
struct Inner<'a> {
    message: &'a str,
    #[serde(rename = "type")]
    kind: ErrorType,
    code: &'a str,
}

/// The envelope.
#[derive(Serialize)]
struct Envelope<'a> {
    error: Inner<'a>,
}

impl ApiError {
    /// 401 for a request with no key (S-3.1).
    pub(crate) fn missing_key() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            kind: ErrorType::AuthenticationError,
            code: "unauthorized",
            message: "Missing API key: send Authorization: Bearer <key>.".to_owned(),
        }
    }

    /// 401 for a request with a key that is not the Gateway's (S-3.1).
    pub(crate) fn wrong_key() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            kind: ErrorType::AuthenticationError,
            code: "unauthorized",
            message: "Incorrect API key provided.".to_owned(),
        }
    }

    /// 404 for a path no route serves (S-4.16, S-4.17).
    pub(crate) fn route_not_found() -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            kind: ErrorType::InvalidRequestError,
            code: "route_not_found",
            message: "API endpoint not found".to_owned(),
        }
    }

    /// 405 for a path served with other methods (S-4.17).
    pub(crate) fn method_not_allowed(method: &str, path: &str) -> Self {
        Self {
            status: StatusCode::METHOD_NOT_ALLOWED,
            kind: ErrorType::InvalidRequestError,
            code: "method_not_allowed",
            message: format!("Method {method} is not allowed on {path}"),
        }
    }

    /// The answer: the envelope, with `WWW-Authenticate: Bearer` on a 401.
    pub(crate) fn into_response(self) -> Response {
        let envelope = Envelope {
            error: Inner {
                message: &self.message,
                kind: self.kind,
                code: self.code,
            },
        };
        let body = serde_json::to_vec(&envelope).unwrap_or_default();
        let mut response = json(self.status, body);
        if self.status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

/// A 405 answer naming the methods the path takes in `Allow` (S-4.17).
pub(crate) fn method_not_allowed(method: &str, path: &str, allowed: &[&str]) -> Response {
    let mut response = ApiError::method_not_allowed(method, path).into_response();
    if let Ok(value) = HeaderValue::from_str(&allowed.join(", ")) {
        response.headers_mut().insert(ALLOW, value);
    }
    response
}

/// A JSON answer with `status` and `body`.
pub(crate) fn json(status: StatusCode, body: Vec<u8>) -> Response {
    let length = body.len();
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
    response
}

/// An answer with `status` and an empty body, such as the `Host` check's
/// bare 403 (C-1.5, C-11.1).
pub(crate) fn bare(status: StatusCode) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(CONTENT_LENGTH, HeaderValue::from(0usize));
    response
}
