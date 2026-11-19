//! The one route registry (R-25): every route the Gateway serves, with its
//! method and who may call it, and how a request finds its route (S-4.16,
//! S-4.17).

use axum::http::StatusCode;
use axum::response::Response;

use super::Gate;
use super::admin;
use super::error::json;

/// Who may call a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    /// Anyone the `Host` check admits; no key (C-2.1).
    Open,
    /// Callers with the key (C-10.1).
    Key,
    /// Callers on this computer with the key; a peer elsewhere gets a bare
    /// 403 before the key is looked at (C-3.7).
    ThisComputerKey,
}

/// How a route answers.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Answer {
    /// At once, from the Gateway's state.
    Now(fn(&Gate) -> Response),
    /// `POST /v1/chat/completions`: reads the body and relays it to a model
    /// server ([`crate::chat`]).
    Chat,
}

/// One route.
#[derive(Debug)]
pub(crate) struct Route {
    /// The exact path.
    pub(crate) path: &'static str,
    /// The method.
    pub(crate) method: &'static str,
    /// Who may call it.
    pub(crate) access: Access,
    /// Its answer.
    pub(crate) answer: Answer,
}

/// Every route the Gateway serves.
pub(crate) const ROUTES: &[Route] = &[
    Route {
        path: "/health",
        method: "GET",
        access: Access::Open,
        answer: Answer::Now(health),
    },
    Route {
        path: "/v1/models",
        method: "GET",
        access: Access::Key,
        answer: Answer::Now(models),
    },
    Route {
        path: "/v1/chat/completions",
        method: "POST",
        access: Access::Key,
        answer: Answer::Chat,
    },
    Route {
        path: "/admin/profiles",
        method: "GET",
        access: Access::Key,
        answer: Answer::Now(admin::profiles),
    },
    Route {
        path: "/admin/status",
        method: "GET",
        access: Access::Key,
        answer: Answer::Now(admin::status),
    },
    Route {
        path: "/admin/progress",
        method: "GET",
        access: Access::Key,
        answer: Answer::Now(admin::progress),
    },
    Route {
        path: "/shutdown",
        method: "POST",
        access: Access::ThisComputerKey,
        answer: Answer::Now(admin::shutdown),
    },
];

/// llama-server's own routes, written as S-4.16 compares them (no `/` at
/// either end, lower case).
const LLAMA_SERVER_PATHS: &[&str] = &[
    "apply-template",
    "audio/transcriptions",
    "chat/completions",
    "chat/completions/input_tokens",
    "completion",
    "completions",
    "cors-proxy",
    "detokenize",
    "embedding",
    "embeddings",
    "health",
    "infill",
    "lora-adapters",
    "metrics",
    "models",
    "models/load",
    "models/sse",
    "models/unload",
    "props",
    "rerank",
    "reranking",
    "responses",
    "responses/input_tokens",
    "slots",
    "tokenize",
    "tools",
    "v1/chat/completions/control",
    "v1/chat/completions/input_tokens",
    "v1/health",
    "v1/rerank",
    "v1/reranking",
    "v1/responses/input_tokens",
    "v1/stream",
    "v1/streams/lookup",
];

/// What a request's method and path lead to.
#[derive(Debug)]
pub(crate) enum Found {
    /// The route that serves it.
    Route(&'static Route),
    /// No route: 404 `route_not_found`.
    Missing,
    /// The path is served with these other methods: 405.
    MethodNotAllowed(Vec<&'static str>),
}

/// Finds the route for `method` and `path`. A path on llama-server's list
/// (S-4.16) that no route serves with `method` is not found, even when it is
/// served with another method.
pub(crate) fn find(method: &str, path: &str) -> Found {
    let mut methods = Vec::new();
    for route in ROUTES.iter().filter(|route| route.path == path) {
        if route.method == method {
            return Found::Route(route);
        }
        methods.push(route.method);
    }
    if methods.is_empty() || is_llama_server_path(path) {
        Found::Missing
    } else {
        Found::MethodNotAllowed(methods)
    }
}

/// Whether `path` is one of llama-server's own routes (S-4.16).
fn is_llama_server_path(path: &str) -> bool {
    let path = path.trim_matches('/').to_ascii_lowercase();
    path.starts_with("slots/") || LLAMA_SERVER_PATHS.contains(&path.as_str())
}

/// `GET /health`: `{"status":"ok"}` (C-2.1; the owner's sprint-1 answer).
fn health(_: &Gate) -> Response {
    json(StatusCode::OK, br#"{"status":"ok"}"#.to_vec())
}

/// `GET /v1/models`: the models that can answer now (C-5.1, S-9.1).
fn models(gate: &Gate) -> Response {
    json(StatusCode::OK, gate.models.list_body())
}

#[cfg(test)]
mod tests {
    use super::{Access, Found, find};

    #[test]
    fn served_paths_find_their_route() {
        let Found::Route(route) = find("GET", "/health") else {
            panic!("no /health");
        };
        assert_eq!(route.access, Access::Open);
        let Found::Route(route) = find("GET", "/v1/models") else {
            panic!("no /v1/models");
        };
        assert_eq!(route.access, Access::Key);
        for path in ["/admin/profiles", "/admin/status", "/admin/progress"] {
            let Found::Route(route) = find("GET", path) else {
                panic!("no {path}");
            };
            assert_eq!(route.access, Access::Key, "{path}");
        }
        let Found::Route(route) = find("POST", "/shutdown") else {
            panic!("no /shutdown");
        };
        assert_eq!(route.access, Access::ThisComputerKey);
    }

    #[test]
    fn s4_17_unknown_paths_are_not_found_and_other_methods_not_allowed() {
        assert!(matches!(find("GET", "/nope"), Found::Missing));
        assert!(matches!(find("GET", "/admin/nope"), Found::Missing));
        assert!(matches!(find("GET", "/Health"), Found::Missing));
        let Found::MethodNotAllowed(methods) = find("POST", "/v1/models") else {
            panic!("POST /v1/models was not refused as a method");
        };
        assert_eq!(methods, ["GET"]);
        let Found::MethodNotAllowed(methods) = find("GET", "/shutdown") else {
            panic!("GET /shutdown was not refused as a method");
        };
        assert_eq!(methods, ["POST"]);
    }

    #[test]
    fn s4_16_llama_server_paths_are_not_found_whatever_the_method() {
        for (method, path) in [
            ("POST", "/health"),
            ("HEAD", "/health"),
            ("POST", "/completion"),
            ("GET", "/tokenize"),
            ("POST", "/slots/0"),
            ("GET", "/Props/"),
        ] {
            assert!(
                matches!(find(method, path), Found::Missing),
                "{method} {path}"
            );
        }
    }
}
