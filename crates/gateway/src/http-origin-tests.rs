//! The cross-site check through the real route table (S-3.18): a request
//! whose `Origin` is not the Gateway's own address is refused on every
//! route, whatever key or cookie it carries, before the route runs;
//! requests without `Origin` and the page's own requests are unaffected.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::StatusCode;
use axum::response::Response;

use super::tests::served;
use super::{Served, respond};

const HERE: &str = "127.0.0.1:5000";
const ELSEWHERE: &str = "192.168.1.20:5000";

/// `method path` from `peer` with `headers` (a `Host` naming this computer
/// unless `headers` has one) and `body`.
fn request(
    method: &str,
    path: &str,
    peer: &str,
    headers: &[(&str, &str)],
    body: &'static str,
) -> Request {
    let mut builder = Request::builder().method(method).uri(path);
    if !headers.iter().any(|(name, _)| *name == "host") {
        builder = builder.header("host", "127.0.0.1:8081");
    }
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let mut request = builder.body(Body::from(body)).unwrap();
    let peer: SocketAddr = peer.parse().unwrap();
    request.extensions_mut().insert(ConnectInfo(peer));
    request
}

async fn json(response: Response) -> serde_json::Value {
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

/// The cookie `/auth` sets with the right key, as `name=value`.
async fn signed_in(served: &Served) -> String {
    let response = respond(served, request("GET", "/auth?key=the-key", HERE, &[], "")).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    let set = response.headers()["set-cookie"].to_str().unwrap();
    set.split(';').next().unwrap().to_owned()
}

/// One route of each kind: open, key or cookie, for this computer with the
/// key or cookie, the page's (no key from this computer), the sign-in link
/// (its own checks), and routes that change something.
const ROUTES: [(&str, &str, &str); 12] = [
    ("GET", "/health", ""),
    ("GET", "/v1/models", ""),
    ("GET", "/v1/models/", ""),
    ("GET", "/v1/models/org/name:Q4_K_M", ""),
    ("GET", "/admin/model-chat-template?model=m", ""),
    ("GET", "/admin/status", ""),
    ("GET", "/admin/system", ""),
    ("GET", "/config/", ""),
    ("GET", "/auth?key=the-key", ""),
    ("POST", "/admin/unload-model", r#"{"model": "m"}"#),
    (
        "POST",
        "/v1/chat/completions",
        r#"{"model": "m", "messages": []}"#,
    ),
    ("POST", "/shutdown", ""),
];

#[tokio::test]
async fn s3_18_a_request_from_another_website_is_refused_on_every_route_kind() {
    let served = served(true);
    let cookie = signed_in(&served).await;
    let credentials = [
        vec![],
        vec![("authorization", "Bearer the-key")],
        vec![("x-api-key", "the-key")],
        vec![
            ("cookie", cookie.as_str()),
            ("sec-fetch-site", "cross-site"),
        ],
        vec![
            ("cookie", cookie.as_str()),
            ("sec-fetch-site", "same-origin"),
        ],
    ];
    let origins = [
        "http://evil.example",
        "https://evil.example:8081",
        "null",
        "http://127.0.0.1:8082",
        "http://localhost:8081",
        "ftp://127.0.0.1:8081",
        "http://127.0.0.1:8081/",
        "",
    ];
    for (method, path, body) in ROUTES {
        for credential in &credentials {
            for origin in origins {
                // An empty origin is named as `""` (S-3.18, D-136).
                let named = if origin.is_empty() { "\"\"" } else { origin };
                let mut headers = credential.clone();
                headers.push(("origin", origin));
                headers.push(("content-type", "application/json"));
                let response = respond(&served, request(method, path, HERE, &headers, body)).await;
                assert_eq!(
                    response.status(),
                    StatusCode::FORBIDDEN,
                    "{method} {path} {headers:?}"
                );
                assert!(response.headers().get("www-authenticate").is_none());
                assert!(response.headers().get("set-cookie").is_none());
                assert_eq!(
                    json(response).await,
                    serde_json::json!({"error": {
                        "message": format!("Requests from {named} are not allowed."),
                        "type": "authentication_error",
                        "code": "origin_not_allowed",
                    }}),
                    "{method} {path} {headers:?}"
                );
            }
        }
    }
    // The route never ran: no stop was asked for.
    assert!(!*served.gate.stop.watch().borrow());
}

#[tokio::test]
async fn s3_18_every_origin_header_must_be_the_gateway_s_own() {
    let served = served(true);
    let headers = [
        ("authorization", "Bearer the-key"),
        ("origin", "http://127.0.0.1:8081"),
        ("origin", "http://evil.example"),
    ];
    let response = respond(&served, request("GET", "/admin/status", HERE, &headers, "")).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        json(response).await["error"]["message"],
        "Requests from http://evil.example are not allowed."
    );
}

#[tokio::test]
async fn s3_18_the_gateway_s_own_address_and_requests_without_origin_pass() {
    let served = served(true);
    let cookie = signed_in(&served).await;
    let bearer = ("authorization", "Bearer the-key");
    let page = [
        ("cookie", cookie.as_str()),
        ("sec-fetch-site", "same-origin"),
    ];
    for headers in [
        // Programs, curl, the Harness client and Workshop send no Origin.
        vec![bearer],
        vec![bearer, ("content-type", "application/json")],
        // The page itself, as the browser sends its calls.
        page.to_vec(),
        [&page[..], &[("origin", "http://127.0.0.1:8081")]].concat(),
        [&page[..], &[("origin", "https://127.0.0.1:8081")]].concat(),
        [&page[..], &[("origin", " HTTP://127.0.0.1:8081 ")]].concat(),
        vec![bearer, ("origin", "http://127.0.0.1:8081")],
    ] {
        let response = respond(&served, request("GET", "/admin/status", HERE, &headers, "")).await;
        assert_eq!(response.status(), StatusCode::OK, "{headers:?}");
    }
    // The page opened as localhost: its Host and Origin both say so.
    let headers = [
        ("host", "LocalHost:8081"),
        ("origin", "http://localhost:8081"),
    ];
    let response = respond(&served, request("GET", "/config/", HERE, &headers, "")).await;
    assert_eq!(response.status(), StatusCode::OK);
    // Without Origin, a keyless request is still judged by S-3.2.
    let response = respond(
        &served,
        request(
            "GET",
            "/config/",
            HERE,
            &[("sec-fetch-site", "cross-site")],
            "",
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn s3_18_earlier_answers_come_first() {
    let served = served(true);
    let evil = ("origin", "http://evil.example");
    // Another computer: the bare 403 of S-3.4.
    let response = respond(
        &served,
        request("GET", "/admin/system", ELSEWHERE, &[evil], ""),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()["content-length"], "0");
    // A path no route serves: 404; a method a path does not take,
    // `OPTIONS` included: 405.
    let response = respond(&served, request("GET", "/nope", HERE, &[evil], "")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    for method in ["OPTIONS", "DELETE"] {
        let response = respond(&served, request(method, "/v1/models", HERE, &[evil], "")).await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method}"
        );
    }
    // A wrong Host: the bare 403 of S-3.5.
    let response = respond(
        &served,
        request(
            "GET",
            "/health",
            HERE,
            &[("host", "evil.example:8081"), evil],
            "",
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()["content-length"], "0");
}
