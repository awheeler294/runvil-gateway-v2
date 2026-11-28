//! The log routes (S-21.2 to S-21.10): `GET /admin/logs/sources`,
//! `GET /admin/logs` and `GET /admin/logs/export`, for this computer only
//! and for the Settings page's sign-in cookie only (S-21.2), never the key
//! alone. The file work runs off the request threads within its time
//! limit: 10 seconds to list or read, 60 to export. Paths are shown as
//! they are (S-21.2); every line has keys hidden (S-21.8, S-21.28).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, PRAGMA,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use super::export;
use super::read::{self, LogRead};
use super::sources::{Listed, Logs};
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};

/// How many lines a read gives when `lines` is left out (S-21.6).
pub(crate) const DEFAULT_LINES: usize = 1000;

/// The most lines a read gives (S-21.6).
pub(crate) const MAX_LINES: usize = 2000;

/// The reason a read gives past its time limit.
pub(crate) const TOO_LONG: &str = "Reading the log took too long.";

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SOURCES: Route = Route {
    method: "GET",
    pattern: "/admin/logs/sources",
    access: Access::ThisComputerCookieOnly,
    scope: Scope::Admin,
    handler: sources,
    lists_problems: false,
    doc: Operation {
        id: "list_log_sources",
        description: "Lists the logs that can be read: the 10 most recently changed model server logs, newest first, then the Gateway's own log and its earlier runs, with each one's id, path, size and whether it is being written now. \
            It only reads. \
            Only the Settings page, opened in a browser from the tray, may call it: the key alone is refused. \
            To read one log, use read_log with its id.",
        tag: Tag::Logs,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The logs, the one shown first and the log folder.",
            content: Content::Json {
                schema: schema::<Listed>,
                example: include_str!("examples/list_log_sources.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static READ: Route = Route {
    method: "GET",
    pattern: "/admin/logs",
    access: Access::ThisComputerCookieOnly,
    scope: Scope::Admin,
    handler: read_log,
    lists_problems: false,
    doc: Operation {
        id: "read_log",
        description: "Gives the end of one log, so you can see why a model failed to load: its last lines, or, sent back with the cursor of the last read, only the whole lines added since (following). \
            It only reads; keys in the lines are shown as `<redacted>`, colour codes are removed and a line longer than 32 KiB comes as several. \
            Only the Settings page, opened in a browser from the tray, may call it: the key alone is refused. \
            To list the logs, use list_log_sources; to save them all, use export_logs.",
        tag: Tag::Logs,
        marks: Marks::READ,
        path: &[],
        query: &[
            Parameter {
                name: "source",
                description: "The log's id, as list_log_sources gives it; left out, the log list_log_sources names as its default.",
                required: false,
                schema: schema::<String>,
                example: "llama-server:0123456789abcdef",
            },
            Parameter {
                name: "cursor",
                description: "The cursor of the last read, to get only the lines added since; left out, the log's last lines.",
                required: false,
                schema: schema::<String>,
                example: "c1.5d2f8e0a4b1c9d7300000000000000000000000000000b8a6c6c616d612d7365727665723a33663961316332376230346436653835",
            },
            Parameter {
                name: "lines",
                description: "The most lines to give, a whole number from 1 to 2000; 1000 when left out.",
                required: false,
                schema: schema::<String>,
                example: "200",
            },
        ],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The lines, or why there are none, and the cursor for the next read.",
            content: Content::Json {
                schema: schema::<LogRead>,
                example: include_str!("examples/read_log.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static EXPORT: Route = Route {
    method: "GET",
    pattern: "/admin/logs/export",
    access: Access::ThisComputerCookieOnly,
    scope: Scope::Admin,
    handler: export_logs,
    lists_problems: false,
    doc: Operation {
        id: "export_logs",
        description: "Gives every listed log packed in one ZIP file to save or send: the last 8 MiB of each at most, and 32 MiB for all together, with keys shown as `<redacted>`. \
            It only reads, and one export is built at a time. \
            Only the Settings page, opened in a browser from the tray, may call it: the key alone is refused. \
            To look at one log here, use read_log instead.",
        tag: Tag::Logs,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The ZIP file, to save with the name `Content-Disposition` gives.",
            content: Content::Text {
                media: "application/zip",
                example: "(the ZIP file's bytes)",
            },
        }],
    },
};

/// Runs `work` off the request threads within `limit` (after the test
/// delay); `None` past it or when it failed.
async fn off_thread<T: Send + 'static>(
    logs: &Arc<Logs>,
    limit: Duration,
    work: impl FnOnce(&Logs) -> T + Send + 'static,
) -> Option<T> {
    let logs = Arc::clone(logs);
    let job = tokio::task::spawn_blocking(move || {
        std::thread::sleep(logs.limits.delay);
        work(&logs)
    });
    tokio::time::timeout(limit, job).await.ok()?.ok()
}

/// `value` as JSON with status 200.
fn ok_json(value: &impl serde::Serialize) -> Response {
    json(
        StatusCode::OK,
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// `GET /admin/logs/sources` (S-21.5).
fn sources(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let limit = gate.logs.limits.read;
        match off_thread(&gate.logs, limit, Logs::list).await {
            Some(listed) => ok_json(&listed),
            None => ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorType::Server,
                "blocking_task_failed",
                "Listing the logs failed or took too long.",
            )
            .into_response(),
        }
    })
}

/// `GET /admin/logs` (S-21.6, S-21.7, S-21.9).
#[expect(
    clippy::needless_pass_by_value,
    reason = "the registry's handlers take the request by value"
)]
fn read_log(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let query = request.uri().query().unwrap_or_default().to_owned();
    Box::pin(async move {
        let wanted = match query_value(&query, "lines") {
            None => DEFAULT_LINES,
            // Digits only: Rust would also read a leading `+`.
            Some(text) => match text.parse::<usize>() {
                Ok(n)
                    if text.bytes().all(|b| b.is_ascii_digit()) && (1..=MAX_LINES).contains(&n) =>
                {
                    n
                }
                _ => {
                    return ApiError::malformed("lines must be a whole number from 1 to 2000.")
                        .with_param("lines")
                        .into_response();
                }
            },
        };
        let source = query_value(&query, "source");
        let cursor = query_value(&query, "cursor");
        let asked = source.clone();
        let limit = gate.logs.limits.read;
        let found = off_thread(&gate.logs, limit, move |logs| {
            read_one(logs, source.as_deref(), cursor.as_deref(), wanted)
        })
        .await;
        match found {
            Some(Some(read)) => ok_json(&read),
            Some(None) => ApiError::new(
                StatusCode::NOT_FOUND,
                ErrorType::InvalidRequest,
                "log_source_not_found",
                "Unknown log source.",
            )
            .into_response(),
            None => {
                let mut read = LogRead::unreadable(None, TOO_LONG, &gate.logs.secrets.values());
                read.source_id = asked;
                ok_json(&read)
            }
        }
    })
}

/// The read of `source` (the default when left out) with `cursor`;
/// `None` when no listed source has that id.
fn read_one(
    logs: &Logs,
    source: Option<&str>,
    cursor: Option<&str>,
    wanted: usize,
) -> Option<LogRead> {
    let listed = logs.list();
    let id = match source {
        Some(id) => id.to_owned(),
        None => match listed.default_source_id {
            Some(id) => id,
            None => return Some(LogRead::none_written()),
        },
    };
    let found = listed.sources.iter().find(|one| one.id == id)?;
    Some(read::read(
        found,
        (cursor, wanted),
        logs.tag,
        &logs.secrets.values(),
    ))
}

/// Lets the export go when dropped. The export's own work holds it, so an
/// export past its time limit still keeps another from starting until its
/// work has ended; a work that never runs drops it too.
struct Exporting(Arc<Logs>);

impl Drop for Exporting {
    fn drop(&mut self) {
        self.0.exporting.store(false, Ordering::Release);
    }
}

/// `GET /admin/logs/export` (S-21.10).
fn export_logs(gate: Arc<Gate>, _: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let logs = &gate.logs;
        if logs.exporting.swap(true, Ordering::AcqRel) {
            return ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                ErrorType::RateLimit,
                "log_export_running",
                "A log export is already running. Wait for it to finish and try again.",
            )
            .into_response();
        }
        let exporting = Exporting(Arc::clone(logs));
        let limit = logs.limits.export;
        let built = off_thread(logs, limit, move |logs| {
            let _exporting = exporting;
            export::build(&logs.list().sources, &logs.limits, &logs.secrets.values())
        })
        .await;
        match built {
            Some(Ok(bytes)) => zip_answer(bytes),
            Some(Err(reason)) => failed(&reason),
            None => failed("it failed or took too long"),
        }
    })
}

/// 500 `log_export_failed`, the reason logged (keys hidden there too).
fn failed(reason: &str) -> Response {
    tracing::warn!("the log export could not be built: {reason}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "log_export_failed",
        "The log export could not be built.",
    )
    .into_response()
}

/// The export's answer, with S-21.10's headers.
fn zip_answer(bytes: Vec<u8>) -> Response {
    let length = bytes.len();
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
    if let Ok(value) = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}\"",
        export::file_name(time::OffsetDateTime::now_utc())
    )) {
        headers.insert(CONTENT_DISPOSITION, value);
    }
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate, private"),
    );
    headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    response
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
