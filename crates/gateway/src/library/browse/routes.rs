//! The routes the folder browser signs up: `GET /admin/folders/suggested`
//! (S-19.20) and `GET /admin/folders?path=&show_hidden=` (S-19.21 to
//! S-19.23), for this computer only (C-10.4, S-3.4), with the key or the
//! sign-in cookie (S-3.6), the cookie only from the page itself. Paths are
//! shown as they are to every caller these routes admit (S-19.20, S-19.23).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Listing, Refusal};
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::operation::{Answer, Content, Marks, Operation, Parameter, Tag, schema};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::protected::private_problem;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SUGGESTED: Route = Route {
    method: "GET",
    pattern: "/admin/folders/suggested",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: suggested,
    lists_problems: false,
    doc: Operation {
        id: "suggest_folders",
        description: "Suggests folders other apps keep models in, for choosing scan folders: LM Studio's folders, then Ollama's, each only when it holds a downloaded model. \
            It changes nothing and only reads folder names and Ollama's manifests. \
            Network paths, other apps' private folders and system or credential folders are never suggested. \
            To look inside a folder, use browse_folders instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The suggested folders, as the disk names them.",
            content: Content::Json {
                schema: schema::<Suggested>,
                example: include_str!("examples/suggest_folders.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static BROWSE: Route = Route {
    method: "GET",
    pattern: "/admin/folders",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: browse,
    lists_problems: false,
    doc: Operation {
        id: "browse_folders",
        description: "Lists a folder's subfolders, inside allowed places only (the home folder, this computer's fixed drives, the Hugging Face caches, scan folders and other apps' model folders), so a scan folder can be picked by browsing. \
            It changes nothing; links are judged by their stored targets before they are followed. \
            A network or device path, a mapped network drive and another app's private folder are refused with 403 `folder_not_browsable` before anything is looked at on the disk. \
            To get folders worth starting from, use suggest_folders instead.",
        tag: Tag::OnComputer,
        marks: Marks::READ,
        path: &[],
        query: &[
            Parameter {
                name: "path",
                description: "The folder: empty for the home folder, `~` or `~/...` for it or inside it, `.` and `..` worked out from the text.",
                required: false,
                schema: schema::<String>,
                example: "~/models",
            },
            Parameter {
                name: "show_hidden",
                description: "Whether folders whose name starts with `.` are listed: true or 1, false or 0 (the default).",
                required: false,
                schema: schema::<bool>,
                example: "false",
            },
        ],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The folder and its subfolders.",
            content: Content::Json {
                schema: schema::<Listing>,
                example: include_str!("examples/browse_folders.json"),
            },
        }],
    },
};

/// `GET /admin/folders/suggested`'s answer (S-19.20).
#[derive(Serialize, JsonSchema)]
#[schemars(inline)]
struct Suggested {
    /// The folders, as the disk names them.
    folders: Vec<String>,
}

/// A 403 `folder_not_browsable` with `message`.
fn not_browsable(message: String) -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        ErrorType::Authentication,
        "folder_not_browsable",
        message,
    )
}

/// `refusal`'s answer (S-19.22).
pub(super) fn refused(refusal: Refusal) -> ApiError {
    match refusal {
        Refusal::Network => not_browsable(
            "A network or device path can't be browsed: only folders on this computer's drives may be (Windows would contact the computer it names).".to_owned(),
        ),
        Refusal::Private(path) => not_browsable(private_problem("path", &path)),
        Refusal::Missing(path) => ApiError::new(
            StatusCode::NOT_FOUND,
            ErrorType::InvalidRequest,
            "folder_not_found",
            format!("Path does not exist: {path}"),
        ),
        Refusal::NotAllowed => not_browsable(
            "Path is not in the browseable allowlist. Add it as a scan folder first, or pick a folder under your home folder.".to_owned(),
        ),
        Refusal::Credential => not_browsable(
            "Credential or configuration directories are not browseable.".to_owned(),
        ),
        Refusal::System => not_browsable("System directories are not browseable.".to_owned()),
        Refusal::NotFolder(path) => ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorType::InvalidRequest,
            "invalid_folder",
            format!("Not a directory: {path}"),
        ),
        Refusal::Denied(path) => not_browsable(format!("Permission denied reading {path}")),
        Refusal::Unreadable(path) => ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorType::Server,
            "folder_read_error",
            format!("Could not read {path}"),
        ),
        Refusal::Task(reason) => task_failed(&reason),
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

/// `show_hidden` as given: `true` or `1`, `false` or `0`, any letter case;
/// false when not given; else 400 `malformed_request` (S-19.22).
pub(super) fn show_hidden(given: Option<&str>) -> Result<bool, ApiError> {
    match given {
        None => Ok(false),
        Some(word) if word == "1" || word.eq_ignore_ascii_case("true") => Ok(true),
        Some(word) if word == "0" || word.eq_ignore_ascii_case("false") => Ok(false),
        Some(_) => Err(ApiError::malformed(
            "show_hidden must be true, false, 1 or 0",
        )),
    }
}

/// `GET /admin/folders/suggested` (S-19.20).
fn suggested(gate: Arc<Gate>, _request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        match Arc::clone(&gate.library).suggested_folders().await {
            Ok(folders) => answer(
                StatusCode::OK,
                serde_json::to_vec(&Suggested {
                    folders: folders
                        .iter()
                        .map(|folder| folder.to_string_lossy().into_owned())
                        .collect(),
                })
                .unwrap_or_default(),
            ),
            Err(reason) => task_failed(&reason).into_response(),
        }
    })
}

/// `GET /admin/folders?path=&show_hidden=` (S-19.21 to S-19.23).
fn browse(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let query = parts.uri.query().unwrap_or_default().to_owned();
    Box::pin(async move {
        let listed = async {
            let hidden = show_hidden(query_value(&query, "show_hidden").as_deref())?;
            let path = query_value(&query, "path").unwrap_or_default();
            Arc::clone(&gate.library)
                .browse(path, hidden)
                .await
                .map_err(refused)
        };
        match listed.await {
            Ok(listing) => answer(
                StatusCode::OK,
                serde_json::to_vec(&listing).unwrap_or_default(),
            ),
            Err(error) => error.into_response(),
        }
    })
}
