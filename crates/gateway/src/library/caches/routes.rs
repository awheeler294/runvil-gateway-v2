//! The routes the cache sizes sign up: `GET /admin/caches` (S-19.36) and
//! `GET /admin/caches/{key}` (S-19.37), for this computer only (C-10.4,
//! S-3.4), with the key or the sign-in cookie (S-3.6), the cookie only from
//! the page itself. Paths are shown as they are to every caller these
//! routes admit (S-3.9).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Entry, Sizes};
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, Params, ROUTES, Route};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SIZES: Route = Route {
    method: "GET",
    pattern: "/admin/caches",
    access: Access::ThisComputerKeyOrCookie,
    handler: sizes,
    doc: Operation {
        id: "list_caches",
        description: "Lists the caches on this computer with their sizes: other programs' caches, the Hugging Face caches and the Gateway's own folders, then the free space on the drive of the Gateway's folder. \
            It only reads: links and junctions are never followed, and network folders, other apps' private folders, the home folder and drive roots are never measured. \
            Sizes are kept a minute; a cache that took over 2 seconds to measure is answered with its last size while it is measured again, with `refreshing` true. \
            To see what is in one Hugging Face cache, use list_cache_entries instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        query: &[Parameter {
            name: "refresh",
            description: "Whether every cache is measured again now: 1, true, yes, on, t or y (any letter case); 0, false, no, off, f, n or left out keeps sizes measured in the last minute.",
            required: false,
            schema: schema::<String>,
            example: "1",
        }],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The caches, their sizes and the free space.",
            content: Content::Json {
                schema: schema::<Sizes>,
                example: include_str!("examples/list_caches.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ENTRIES: Route = Route {
    method: "GET",
    pattern: "/admin/caches/{key}",
    access: Access::ThisComputerKeyOrCookie,
    handler: entries,
    doc: Operation {
        id: "list_cache_entries",
        description: "Lists what is directly in one Hugging Face cache (`hf_xet`, `hf_assets`, `hf_datasets` or `hf_hub`), largest first, a folder's size being everything below it. \
            It only reads, and nothing in it can be deleted through the Gateway. \
            Links, junctions and other apps' private folders are left out; any other key gets 400 `malformed_request`. \
            To get every cache's size, use list_caches instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The entries, largest first, then by path.",
            content: Content::Json {
                schema: schema::<Breakdown>,
                example: include_str!("examples/list_cache_entries.json"),
            },
        }],
    },
};

/// `GET /admin/caches/{key}`'s answer (S-19.37).
#[derive(Serialize, JsonSchema)]
#[schemars(inline)]
struct Breakdown {
    /// Every entry directly in the cache's measured folders.
    entries: Vec<Entry>,
    /// Whether measuring ran out of time: then the list or some sizes are
    /// short.
    truncated: bool,
}

/// `refresh` as given (S-19.36): `1`, `true`, `yes`, `on`, `t` or `y`, any
/// letter case, is true; `0`, `false`, `no`, `off`, `f`, `n` or not given
/// is false; anything else is 400 `malformed_request`.
pub(super) fn refresh(given: Option<&str>) -> Result<bool, ApiError> {
    let Some(word) = given else {
        return Ok(false);
    };
    let word = word.to_ascii_lowercase();
    if ["1", "true", "yes", "on", "t", "y"].contains(&word.as_str()) {
        Ok(true)
    } else if ["0", "false", "no", "off", "f", "n"].contains(&word.as_str()) {
        Ok(false)
    } else {
        Err(ApiError::malformed(
            "refresh must be one of 1, true, yes, on, t, y, 0, false, no, off, f or n",
        ))
    }
}

/// 500 `blocking_task_failed` for `reason` (decision 13).
fn task_failed(reason: &str) -> ApiError {
    let message = format!("reading the disk failed: {reason}");
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
}

/// `GET /admin/caches` (S-19.36).
fn sizes(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let query = parts.uri.query().unwrap_or_default().to_owned();
    Box::pin(async move {
        let refresh = match refresh(query_value(&query, "refresh").as_deref()) {
            Ok(refresh) => refresh,
            Err(error) => return error.into_response(),
        };
        match Arc::clone(&gate.library).cache_sizes(refresh).await {
            Ok(sizes) => answer(
                StatusCode::OK,
                serde_json::to_vec(&sizes).unwrap_or_default(),
            ),
            Err(reason) => task_failed(&reason).into_response(),
        }
    })
}

/// `GET /admin/caches/{key}` (S-19.37).
fn entries(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let key = parts
        .extensions
        .get::<Params>()
        .and_then(|params| params.get("key"))
        .unwrap_or_default()
        .to_owned();
    Box::pin(async move {
        match Arc::clone(&gate.library).cache_entries(key).await {
            Ok(Some((entries, truncated))) => answer(
                StatusCode::OK,
                serde_json::to_vec(&Breakdown { entries, truncated }).unwrap_or_default(),
            ),
            Ok(None) => ApiError::malformed("Only Hugging Face caches have a directory breakdown.")
                .into_response(),
            Err(reason) => task_failed(&reason).into_response(),
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn s19_36_refresh_words_any_letter_case() {
        for word in ["1", "true", "YES", "On", "t", "Y"] {
            assert_eq!(super::refresh(Some(word)).ok(), Some(true), "{word}");
        }
        for word in ["0", "False", "no", "OFF", "f", "n"] {
            assert_eq!(super::refresh(Some(word)).ok(), Some(false), "{word}");
        }
        assert_eq!(super::refresh(None).ok(), Some(false));
        for word in ["", "2", "maybe", " 1"] {
            assert!(super::refresh(Some(word)).is_err(), "{word}");
        }
    }
}
