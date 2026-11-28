//! The route the web search signs up: `POST /v1/tools/web_search` (C-6.1),
//! with the key or, from a program on this computer, keyless (S-3.2); a
//! request from another website is refused before it runs (S-3.18).

use std::sync::Arc;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Deserialize;

use super::clean::Reply;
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
static WEB_SEARCH: Route = Route {
    method: "POST",
    pattern: "/v1/tools/web_search",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: web_search,
    lists_problems: false,
    doc: Operation {
        id: "web_search",
        description: "Searches the web through the search provider set up in `[tools.web_search]` (Brave Search) and gives back its results, cleaned: markup and tracking parameters removed, broken links dropped, at most a few results per site. \
            Options left out take the configured defaults; `count` is held to the configured most. \
            Without a `[tools.web_search]` section it answers 404 `not_found`, and with no key for the provider 503 `upstream_unavailable`. \
            Each call asks the provider once and uses the owner's search quota; it is given up after 25 seconds.",
        tag: Tag::Search,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<SearchRequest>,
            example: include_str!("examples/web_search-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The cleaned results.",
            content: Content::Json {
                schema: schema::<Reply>,
                example: include_str!("examples/web_search.json"),
            },
        }],
    },
};

/// A search (C-6.1), for the OpenAPI document only: the route checks the
/// body itself ([`super::request`]), so its refusals keep the spec's words.
#[derive(Deserialize, JsonSchema)]
#[expect(
    dead_code,
    reason = "only its shape is used; the route reads the body itself"
)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WebSearchRequest", description = "A web search (C-6.1).")]
pub(super) struct SearchRequest {
    /// What to search for: 1 to 512 characters once trimmed.
    pub(super) query: String,
    /// How many results; left out, the configured default; held to 1 to
    /// the configured most.
    pub(super) count: Option<f64>,
    /// How recent: `pd`, `pw`, `pm`, `py` or `YYYY-MM-DDtoYYYY-MM-DD`.
    pub(super) freshness: Option<String>,
    /// A country, two letters.
    pub(super) country: Option<String>,
    /// A language, two or three letters.
    pub(super) search_lang: Option<String>,
    /// `off`, `moderate` or `strict`.
    pub(super) safesearch: Option<String>,
    /// Only results from these domains or their subdomains.
    pub(super) include_domains: Option<Vec<String>>,
    /// No results from these domains or their subdomains.
    pub(super) exclude_domains: Option<Vec<String>>,
}

/// `POST /v1/tools/web_search` ([`super::route::search`]).
fn web_search(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::route::search(&gate.chat.search, request).await })
}

#[cfg(test)]
mod tests {
    use super::SearchRequest;

    #[test]
    fn c6_1_the_documented_example_is_a_search_request() {
        let example: SearchRequest =
            serde_json::from_str(include_str!("examples/web_search-request.json")).unwrap();
        assert_eq!(example.query, "rust release notes");
    }
}
