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
        sheets: Arc::new(crate::download::sheet::Sheets::for_tests()),
        logs: Arc::new(crate::log::sources::Logs::new(
            std::path::PathBuf::new(),
            crate::log::Secrets::default(),
            Arc::new(Vec::new),
        )),
        monitor: Arc::new(crate::log::monitor::Monitor::new(
            true,
            crate::log::Secrets::default(),
        )),
        speed: crate::llama::speed::Speed::new(10),
    }
}

/// The answer to `request` from `gate` through the real route table, as
/// the main listener gets it.
pub(crate) async fn call(gate: &Arc<Gate>, request: Request) -> Response {
    let served = Served {
        gate: Arc::clone(gate),
        table: real_table(),
        listener: super::Listener::Main,
    };
    respond(&served, request).await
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
fn s4_17_unknown_paths_are_not_found_and_other_methods_not_allowed() {
    let table = real_table();
    assert!(matches!(table.find("GET", "/nope"), Found::Missing));
    assert!(matches!(table.find("GET", "/admin/nope"), Found::Missing));
    assert!(matches!(table.find("GET", "/Health"), Found::Missing));
    // `/v1/models/` is the list too (S-9.1); a path one letter off is not.
    assert!(matches!(table.find("GET", "/v1/model"), Found::Missing));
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
