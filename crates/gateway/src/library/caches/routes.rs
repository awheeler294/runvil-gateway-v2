//! The routes the cache sizes sign up: `GET /admin/caches` (S-19.36),
//! `GET /admin/caches/{key}` (S-19.37) and `POST /admin/caches/clear`
//! (S-19.38), for this computer only (C-10.4,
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
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::rows::KEYS;
use super::{Cleared, Entry, Sizes};
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::body::read_json;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, Parameter, RequestBody, Tag, piece, schema,
};
use crate::http::registry::{Access, Params, ROUTES, Route, Scope};

/// The words for one cache's path (E-2.2).
const KEY_PATH: &[Parameter] = &[piece(
    "key",
    "Which Hugging Face cache: `hf_xet`, `hf_assets`, `hf_datasets` or `hf_hub`, as list_caches gives it.",
    "hf_hub",
)];

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SIZES: Route = Route {
    method: "GET",
    pattern: "/admin/caches",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: sizes,
    lists_problems: false,
    doc: Operation {
        id: "list_caches",
        description: "Lists the caches on this computer with their sizes: other programs' caches, the Hugging Face caches and the Gateway's own folders, then the free space on the drive of the Gateway's folder. \
            It only reads: links and junctions are never followed, and network folders, other apps' private folders, the home folder and drive roots are never measured. \
            Sizes are kept a minute; a cache that took over 2 seconds to measure is answered with its last size while it is measured again, with `refreshing` true. \
            To see what is in one Hugging Face cache, use list_cache_entries instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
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
    scope: Scope::Read,
    handler: entries,
    lists_problems: false,
    doc: Operation {
        id: "list_cache_entries",
        description: "Lists what is directly in one Hugging Face cache (`hf_xet`, `hf_assets`, `hf_datasets` or `hf_hub`), largest first, a folder's size being everything below it. \
            It only reads, and nothing in it can be deleted through the Gateway. \
            Links, junctions and other apps' private folders are left out; any other key gets 400 `malformed_request`. \
            To get every cache's size, use list_caches instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: KEY_PATH,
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

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static CLEAR: Route = Route {
    method: "POST",
    pattern: "/admin/caches/clear",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Admin,
    handler: clear,
    lists_problems: false,
    doc: Operation {
        id: "clear_caches",
        description: "Empties the Gateway's own caches named in `keys`; this cannot be undone. \
            Only `gateway_runtime` (its working files) and `gateway_models` (the models folder, only when named) are ever emptied; \
            every other cache, the Hugging Face cache, other apps' folders, the logs, the settings and the llama.cpp install are never touched, and their result says why. \
            Files a loading or loaded model or a download uses, scan and remembered download folders, and files named by their path in the settings are kept, and links and junctions are removed as links, never followed. \
            New loads, and while the models folder is cleared new downloads, wait until it is done. \
            The answer ends with the cache sizes measured again; to see what a clear would remove first, use list_caches.",
        tag: Tag::OnComputer,
        marks: Marks::DESTRUCTIVE,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<ClearRequest>,
            example: include_str!("examples/clear_caches-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "What each cache named freed, and the sizes now.",
            content: Content::Json {
                schema: schema::<Cleared>,
                example: include_str!("examples/clear_caches.json"),
            },
        }],
    },
};

/// `POST /admin/caches/clear`'s body (S-19.38), for the OpenAPI document
/// only: the route reads the body itself, so its refusals keep the spec's
/// words.
#[derive(Deserialize, JsonSchema)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read only by the tests; the route reads the body itself"
    )
)]
#[schemars(inline)]
struct ClearRequest {
    /// The caches to empty, by key; a key named twice counts once.
    keys: Vec<String>,
}

/// The body `POST /admin/caches/clear` expects, for its 400s.
const CLEAR_SHAPE: &str = "{\"keys\": [\"<key>\", ...]}";

/// The keys `body` names (S-19.38), each once, in the order first named;
/// or the 400 `malformed_request` for a body that is not JSON, `keys` not a
/// list of text, empty or longer than the number of rows (as sent), or a
/// key not listed.
pub(super) fn clear_keys(body: &[u8]) -> Result<Vec<String>, ApiError> {
    let expected = |detail: &str| ApiError::malformed(format!("expected {CLEAR_SHAPE}: {detail}"));
    let object = match serde_json::from_slice(body) {
        Ok(Value::Object(object)) => object,
        Ok(_) => return Err(expected("the body is not a JSON object")),
        Err(error) => return Err(expected(&error.to_string())),
    };
    let given: Vec<String> = match object.get("keys") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or_else(|| expected("`keys` is not a list of text"))?,
        Some(_) => return Err(expected("`keys` is not a list of text")),
        None => return Err(expected("`keys` is missing")),
    };
    if given.is_empty() || given.len() > KEYS.len() {
        return Err(ApiError::malformed(format!(
            "`keys` must name 1 to {} caches",
            KEYS.len()
        )));
    }
    let mut keys: Vec<String> = Vec::new();
    for key in given {
        if !KEYS.contains(&key.as_str()) {
            return Err(ApiError::malformed(format!("Unknown cache key: '{key}'")));
        }
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// `POST /admin/caches/clear` (S-19.38): the keys checked, new loads (and,
/// for the models folder, new downloads) held back while the caches are
/// cleared, then the sizes measured again.
fn clear(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (parts, body) = request.into_parts();
        let bytes = match read_json(&parts, body).await {
            Ok(bytes) => bytes,
            Err(error) => return error.into_response(),
        };
        let keys = match clear_keys(&bytes) {
            Ok(keys) => keys,
            Err(error) => return error.into_response(),
        };
        let loads_held = gate.loads.held().await;
        let drops_saves = keys.iter().any(|key| key == "gateway_runtime");
        let downloads_held = keys
            .iter()
            .any(|key| key == "gateway_models")
            .then(|| gate.downloads.hold_clear());
        // The holds go with the disk work, so they last as long as it does,
        // also when the caller goes away meanwhile.
        let holds = (loads_held, downloads_held);
        let results = match Arc::clone(&gate.library).clear_caches(keys, holds).await {
            Ok(results) => results,
            Err(reason) => return task_failed(&reason).into_response(),
        };
        // The working files held the kept saved conversations (S-19.38).
        if drops_saves {
            gate.loads.drop_kept_save();
        }
        match Arc::clone(&gate.library).cache_sizes(true).await {
            Ok(sizes) => answer(
                StatusCode::OK,
                serde_json::to_vec(&Cleared::new(results, sizes)).unwrap_or_default(),
            ),
            Err(reason) => task_failed(&reason).into_response(),
        }
    })
}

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

    #[test]
    fn s19_38_key_list_checks() {
        let message = |body: &str| {
            let error = super::clear_keys(body.as_bytes()).unwrap_err();
            assert_eq!(
                error.status(),
                axum::http::StatusCode::BAD_REQUEST,
                "{body}"
            );
            let error = error.object();
            assert_eq!(error["code"], "malformed_request", "{body}");
            error["message"].as_str().unwrap().to_owned()
        };
        let shape = "expected {\"keys\": [\"<key>\", ...]}: ";
        assert!(message("not json").starts_with(shape));
        assert_eq!(
            message("[]"),
            format!("{shape}the body is not a JSON object")
        );
        assert_eq!(message("{}"), format!("{shape}`keys` is missing"));
        for keys in ["\"gateway_runtime\"", "[1]", "[\"uv\", null]", "{}"] {
            assert_eq!(
                message(&format!("{{\"keys\": {keys}}}")),
                format!("{shape}`keys` is not a list of text"),
                "{keys}"
            );
        }
        let many = vec!["\"uv\""; 20].join(", ");
        for keys in ["[]".to_owned(), format!("[{many}]")] {
            assert_eq!(
                message(&format!("{{\"keys\": {keys}}}")),
                "`keys` must name 1 to 19 caches"
            );
        }
        assert_eq!(
            message(r#"{"keys": ["gateway_runtime", "Gateway_Models", "clear"]}"#),
            "Unknown cache key: 'Gateway_Models'"
        );
        // A key named twice counts once, in the order first named.
        let keys =
            super::clear_keys(br#"{"keys": ["hf_hub", "gateway_runtime", "hf_hub"]}"#).unwrap();
        assert_eq!(keys, ["hf_hub", "gateway_runtime"]);
        let all: Vec<String> = super::KEYS.iter().map(|key| format!("\"{key}\"")).collect();
        let keys = super::clear_keys(format!("{{\"keys\": [{}]}}", all.join(",")).as_bytes());
        assert_eq!(keys.unwrap().len(), 19);
        // The documented example is a body the route takes.
        let example = include_str!("examples/clear_caches-request.json");
        let documented: super::ClearRequest = serde_json::from_str(example).unwrap();
        assert_eq!(
            super::clear_keys(example.as_bytes()).unwrap(),
            documented.keys
        );
    }
}
