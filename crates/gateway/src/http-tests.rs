use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;

use super::error::json;
use super::registry::{Access, Found, Params, REFUSED_PATHS, ROUTES, Route, Table};
use super::{Gate, Served, respond};
use crate::progress::Progress;
use crate::settings::ApiKey;
use crate::startup::stop::Stop;

pub(crate) fn gate(check_host: bool) -> Gate {
    let models = crate::llama::models::Models::new([], 0);
    let library = Arc::new(
        crate::library::Library::new(std::path::PathBuf::new(), Vec::new(), models.clone())
            .unwrap(),
    );
    Gate {
        port: 8081,
        key: ApiKey::for_tests("the-key"),
        session: crate::auth::Session::for_tests(7),
        check_host,
        trust_loopback: true,
        progress: Progress::new(),
        models: models.clone(),
        stop: Stop::new(),
        chat: crate::chat::Relay::new(crate::chat::Limits::from_seconds(5, 1200, 120)).unwrap(),
        system: Arc::new(crate::system::System::new(Vec::new())),
        library: Arc::clone(&library),
        hf: Arc::new(
            crate::hf::Hf::new(
                "http://127.0.0.1:9".to_owned(),
                crate::hf::OwnToken::default(),
                std::path::PathBuf::new(),
            )
            .unwrap(),
        ),
        request_limit: std::sync::atomic::AtomicUsize::new(crate::http::body::BODY_LIMIT),
        llama: Arc::new(crate::llama::manage::Manage::for_tests()),
        loads: Arc::new(crate::llama::loads::Loads::for_tests(
            models.clone(),
            Arc::clone(&library),
        )),
        downloads: Arc::new(crate::downloads::Downloads::for_tests(
            models,
            library,
            std::path::PathBuf::new(),
        )),
        profiles: Arc::new(crate::settings::profiles::Selection::new(
            &[],
            None,
            std::path::PathBuf::new(),
        )),
        view: Arc::new(crate::settings::view::View::new(std::path::Path::new(""))),
        log_level: crate::log::Level::default(),
        sheets: Arc::new(
            crate::download::sheet::Sheets::new(std::path::Path::new(""), None, None).unwrap(),
        ),
    }
}

/// The table the Gateway builds from every signed-up route.
pub(super) fn real_table() -> Table {
    Table::build(ROUTES.iter(), REFUSED_PATHS.iter().copied()).unwrap()
}

pub(super) fn served(check_host: bool) -> Served {
    Served {
        gate: Arc::new(gate(check_host)),
        table: real_table(),
        listener: super::Listener::Main,
    }
}

fn shutdown_from(peer: Option<&str>) -> Request {
    let mut request = Request::post("/shutdown")
        .header("host", "127.0.0.1:8081")
        .header("authorization", "Bearer the-key")
        .body(Body::empty())
        .unwrap();
    if let Some(peer) = peer {
        let peer: SocketAddr = peer.parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
    }
    request
}

#[tokio::test]
async fn shutdown_refuses_a_peer_on_another_computer_before_the_key() {
    let served = served(false);
    for peer in [
        Some("192.168.1.20:5000"),
        Some("[2001:db8::1]:5000"),
        Some("[::ffff:192.168.1.20]:5000"),
        None,
    ] {
        let answer = respond(&served, shutdown_from(peer)).await;
        assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{peer:?}");
        assert!(!*served.gate.stop.watch().borrow(), "{peer:?}");
    }
}

#[tokio::test]
async fn shutdown_from_this_computer_with_the_key_asks_for_the_stop() {
    for peer in ["127.0.0.1:5000", "[::1]:5000", "[::ffff:127.0.0.1]:5000"] {
        let served = served(true);
        let answer = respond(&served, shutdown_from(Some(peer))).await;
        assert_eq!(answer.status(), StatusCode::ACCEPTED, "{peer}");
        assert!(*served.gate.stop.watch().borrow(), "{peer}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the table lists every route signed up, one entry each"
)]
fn r25_every_route_is_signed_up_with_its_method_and_access() {
    let table = real_table();
    let mut found: Vec<_> = table
        .routes()
        .map(|route| (route.method, route.pattern, route.access))
        .collect();
    found.sort_by_key(|(method, pattern, _)| (*pattern, *method));
    let mut expected = vec![
        ("GET", "/health", Access::Open),
        ("GET", "/openapi.json", Access::KeyOrCookie),
        ("GET", "/v1/models", Access::KeyOrLoopbackTrust),
        ("POST", "/v1/chat/completions", Access::KeyOrLoopbackTrust),
        ("GET", "/admin/profiles", Access::KeyOrCookie),
        ("POST", "/admin/switch-profile", Access::KeyOrCookie),
        ("GET", "/admin/status", Access::KeyOrCookie),
        ("GET", "/admin/progress", Access::KeyOrCookie),
        ("GET", "/admin/system", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/llama/update",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/llama/backend",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/llama/install",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/llama/update",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/llama/backend",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/llama/release-notes",
            Access::ThisComputerKeyOrCookie,
        ),
        ("GET", "/admin/library", Access::ThisComputerKeyOrCookie),
        ("GET", "/admin/model-info", Access::ThisComputerKeyOrCookie),
        (
            "POST",
            "/admin/library/remove",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/library/remove-preview",
            Access::ThisComputerKeyOrCookie,
        ),
        ("GET", "/admin/model-path", Access::ThisComputerKeyOrCookie),
        ("POST", "/admin/reveal", Access::ThisComputerKeyOrCookie),
        ("GET", "/admin/orphans", Access::ThisComputerKeyOrCookie),
        ("GET", "/admin/folders", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/folders/suggested",
            Access::ThisComputerKeyOrCookie,
        ),
        ("GET", "/admin/caches", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/cloud-models",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/cloud-models/refresh",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/caches/{key}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/caches/clear",
            Access::ThisComputerKeyOrCookie,
        ),
        ("POST", "/admin/load-model", Access::KeyOrCookie),
        ("POST", "/admin/unload-model", Access::KeyOrCookie),
        ("GET", "/admin/load-progress", Access::KeyOrCookie),
        ("GET", "/admin/hf/search", Access::ThisComputerKeyOrCookie),
        ("GET", "/admin/hf/token", Access::ThisComputerKeyOrCookie),
        ("PUT", "/admin/hf/token", Access::ThisComputerKeyOrCookie),
        ("DELETE", "/admin/hf/token", Access::ThisComputerKeyOrCookie),
        (
            "POST",
            "/admin/hf/token/validate",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/hf/model/{owner}/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/hf/model/{owner}/{name}/versions",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/hf/model/{owner}/{name}/readme",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/hf/relay/{tag}/{*path}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "HEAD",
            "/admin/hf/relay/{tag}/{*path}",
            Access::ThisComputerKeyOrCookie,
        ),
        ("POST", "/admin/downloads", Access::ThisComputerKeyOrCookie),
        ("GET", "/admin/downloads", Access::ThisComputerKeyOrCookie),
        (
            "DELETE",
            "/admin/downloads/{id}",
            Access::ThisComputerKeyOrCookie,
        ),
        ("GET", "/admin/config", Access::ThisComputerKeyOrCookie),
        ("PUT", "/admin/config", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/config-pending",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/config-dirty",
            Access::ThisComputerKeyOrCookie,
        ),
        // E-1.19.
        ("GET", "/admin/config-log", Access::ThisComputerKeyOrCookie),
        (
            "POST",
            "/admin/config-revert",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/config-apply",
            Access::ThisComputerKeyOrCookie,
        ),
        ("GET", "/admin/env", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/local-models",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "POST",
            "/admin/local-models",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PUT",
            "/admin/local-models",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PATCH",
            "/admin/local-models",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "DELETE",
            "/admin/local-models",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "GET",
            "/admin/settings/{section}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PUT",
            "/admin/settings/{section}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PATCH",
            "/admin/settings/{section}",
            Access::ThisComputerKeyOrCookie,
        ),
        ("GET", "/admin/aliases", Access::ThisComputerKeyOrCookie),
        ("POST", "/admin/aliases", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/aliases/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PUT",
            "/admin/aliases/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PATCH",
            "/admin/aliases/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "DELETE",
            "/admin/aliases/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        ("POST", "/admin/profiles", Access::ThisComputerKeyOrCookie),
        (
            "GET",
            "/admin/profiles/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PUT",
            "/admin/profiles/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "PATCH",
            "/admin/profiles/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        (
            "DELETE",
            "/admin/profiles/{name}",
            Access::ThisComputerKeyOrCookie,
        ),
        ("POST", "/shutdown", Access::ThisComputerKeyOrCookie),
        ("GET", "/auth", Access::ThisComputerRouteChecks),
        ("GET", "/config", Access::ThisComputerNoKey),
        ("GET", "/config/", Access::ThisComputerNoKey),
        ("GET", "/config/{*rest}", Access::ThisComputerNoKey),
    ];
    expected.sort_by_key(|(method, pattern, _)| (*pattern, *method));
    assert_eq!(found, expected);
    for (method, pattern, access) in expected {
        let path = pattern
            .replace("{*rest}", "app.js")
            .replace("{tag}", "0123456789ab")
            .replace("{*path}", "api/models")
            .replace("{owner}", "Qwen")
            .replace("{name}", "Qwen3-4B-GGUF")
            .replace("{id}", "7")
            .replace("{key}", "hf_hub")
            .replace("{section}", "server");
        let Found::Route(route, params) = table.find(method, &path) else {
            panic!("{method} {path} is not found");
        };
        assert_eq!(
            (route.method, route.pattern, route.access),
            (method, pattern, access)
        );
        if path == pattern {
            assert_eq!(params, Params::default());
        } else if pattern.contains("{owner}") {
            assert_eq!(params.get("owner"), Some("Qwen"));
            assert_eq!(params.get("name"), Some("Qwen3-4B-GGUF"));
        } else if pattern.contains("{name}") {
            assert_eq!(params.get("name"), Some("Qwen3-4B-GGUF"));
        } else if pattern.contains("{id}") {
            assert_eq!(params.get("id"), Some("7"));
        } else if pattern.contains("{key}") {
            assert_eq!(params.get("key"), Some("hf_hub"));
        } else if pattern.contains("{section}") {
            assert_eq!(params.get("section"), Some("server"));
        } else if pattern.contains("{tag}") {
            assert_eq!(params.get("tag"), Some("0123456789ab"));
            assert_eq!(params.get("path"), Some("api/models"));
        } else {
            assert_eq!(params.get("rest"), Some("app.js"));
        }
    }
}

#[test]
fn s4_17_unknown_paths_are_not_found_and_other_methods_not_allowed() {
    let table = real_table();
    assert!(matches!(table.find("GET", "/nope"), Found::Missing));
    assert!(matches!(table.find("GET", "/admin/nope"), Found::Missing));
    assert!(matches!(table.find("GET", "/Health"), Found::Missing));
    assert!(matches!(table.find("GET", "/v1/models/"), Found::Missing));
    let Found::MethodNotAllowed(methods) = table.find("POST", "/v1/models") else {
        panic!("POST /v1/models was not refused as a method");
    };
    assert_eq!(methods, ["GET"]);
    let Found::MethodNotAllowed(methods) = table.find("GET", "/shutdown") else {
        panic!("GET /shutdown was not refused as a method");
    };
    assert_eq!(methods, ["POST"]);
}

#[test]
fn s4_16_llama_server_paths_are_not_found_whatever_the_method() {
    let table = real_table();
    for (method, path) in [
        ("POST", "/health"),
        ("HEAD", "/health"),
        ("POST", "/completion"),
        ("GET", "/tokenize"),
        ("POST", "/slots/0"),
        ("GET", "/slots//0"),
        ("GET", "/Props/"),
        ("GET", "/v1/chat/completions/control"),
    ] {
        assert!(
            matches!(table.find(method, path), Found::Missing),
            "{method} {path}"
        );
    }
    assert!(matches!(table.find("GET", "/health"), Found::Route(..)));
}

static NAMED: [Route; 1] = [Route {
    method: "GET",
    pattern: "/things/{owner}/{*rest}",
    access: Access::Open,
    handler: echo,
    lists_problems: false,
    doc: crate::http::registry::operation::FOR_TESTS,
}];

/// Answers with the request's named pieces `owner` and `rest`.
fn echo(_: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let params = request.extensions().get::<Params>();
        let piece = |name| params.and_then(|params| params.get(name)).unwrap_or("?");
        let body = format!("{}|{}", piece("owner"), piece("rest"));
        json(StatusCode::OK, body.into_bytes())
    })
}

#[tokio::test]
async fn r25_named_pieces_reach_the_handler_in_the_request_extensions() {
    let served = Served {
        gate: Arc::new(gate(false)),
        table: Table::build(NAMED.iter(), []).unwrap(),
        listener: super::Listener::Main,
    };
    let request = Request::get("/things/ann/a/b%20c")
        .body(Body::empty())
        .unwrap();
    let answer = respond(&served, request).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let body = axum::body::to_bytes(answer.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(&body[..], b"ann|a/b%20c");
}

#[test]
fn r25_a_route_table_that_cannot_be_built_is_a_start_up_error() {
    static TWICE: [Route; 2] = [NAMED[0], NAMED[0]];
    let refusal = Table::build(TWICE.iter(), []).unwrap_err();
    let error = crate::startup::StartError::from(refusal);
    assert_eq!(
        crate::startup::causes(&error),
        "the route table cannot be built: the route GET /things/{owner}/{*rest} is signed up twice"
    );
}
