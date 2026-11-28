//! The routes the Hugging Face area signs up: `GET /admin/hf/search`
//! (S-17.13), `GET /admin/hf/model/{owner}/{name}` and `.../readme`
//! (S-17.14) and `GET /admin/hf/model/{owner}/{name}/versions` (S-17.17), for this
//! computer only (C-10.4), with the key or the sign-in cookie (S-3.6).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde_json::{Map, Value};

use super::upstream::{MAX_BODY, Purpose, pass_on};
use super::versions::VersionList;
use super::{Hf, TOKEN_PARAMETER, names, readme, search, versions};
use crate::download::hub::{Hub, Retry, encode_part};
use crate::download::list::{self, Advice, ListError};
use crate::download::record::Copies;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, Parameter, Tag, piece, schema,
};
use crate::http::registry::{Access, Credential, Params, ROUTES, Route, Scope};
use crate::library::WAIT;
use crate::library::shared::Outcome;

/// The words for a Hugging Face repo's path (E-2.2).
const REPO_PATH: &[Parameter] = &[
    piece(
        "owner",
        "The Hugging Face repo's owner: the part of `owner/repo` before the `/`.",
        "Qwen",
    ),
    piece(
        "name",
        "The Hugging Face repo's name: the part of `owner/repo` after the `/`.",
        "Qwen3-8B-GGUF",
    ),
];

/// The search's query fields (S-17.13), each optional.
const SEARCH_QUERY: &[Parameter] = &[
    Parameter {
        name: "q",
        description: "Words to look for in model names.",
        required: false,
        schema: schema::<String>,
        example: "qwen3",
    },
    Parameter {
        name: "filter",
        description: "Only `gguf`: models with GGUF files.",
        required: false,
        schema: schema::<String>,
        example: "gguf",
    },
    Parameter {
        name: "sort",
        description: "`downloads`, `trendingScore` or `lastModified`.",
        required: false,
        schema: schema::<String>,
        example: "downloads",
    },
    Parameter {
        name: "direction",
        description: "Only `-1`: largest first.",
        required: false,
        schema: schema::<String>,
        example: "-1",
    },
    Parameter {
        name: "limit",
        description: "How many models, from 1 through 100.",
        required: false,
        schema: schema::<u8>,
        example: "20",
    },
    Parameter {
        name: "full",
        description: "Only `true`: each model's file list too.",
        required: false,
        schema: schema::<String>,
        example: "true",
    },
    Parameter {
        name: "pipeline_tag",
        description: "A task, such as `text-generation`.",
        required: false,
        schema: schema::<String>,
        example: "text-generation",
    },
];

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SEARCH: Route = Route {
    method: "GET",
    pattern: "/admin/hf/search",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: hf_search,
    lists_problems: false,
    doc: Operation {
        id: "search_hugging_face",
        description: "Searches Hugging Face's models and passes back its answer, a JSON list of models in Hugging Face's own shape. \
            It changes nothing on this computer. \
            Fields outside the known set are ignored, and a known field with a value outside its set is refused before anything is sent. \
            For one repo's downloadable versions, use list_model_versions instead.",
        tag: Tag::Finding,
        marks: Marks::READ,
        path: &[],
        query: SEARCH_QUERY,
        headers: &[TOKEN_PARAMETER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Hugging Face's list of models, passed back.",
            content: Content::Json {
                schema: schema::<Vec<Map<String, Value>>>,
                example: include_str!("examples/search_hugging_face.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static MODEL: Route = Route {
    method: "GET",
    pattern: "/admin/hf/model/{owner}/{name}",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: model_page,
    lists_problems: false,
    doc: Operation {
        id: "get_hugging_face_model",
        description: "Gives a Hugging Face repo's model page, with its files' sizes, in Hugging Face's own shape, passed back. \
            It changes nothing on this computer. \
            For the versions the Gateway can download from it, use list_model_versions instead; for its model card, use get_model_readme.",
        tag: Tag::Finding,
        marks: Marks::READ,
        path: REPO_PATH,
        query: &[],
        headers: &[TOKEN_PARAMETER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "Hugging Face's model page, passed back.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: include_str!("examples/get_hugging_face_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static VERSIONS: Route = Route {
    method: "GET",
    pattern: "/admin/hf/model/{owner}/{name}/versions",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: version_list,
    lists_problems: false,
    doc: Operation {
        id: "list_model_versions",
        description: "Lists the versions of a Hugging Face repo the Gateway can download, one per quantization, with their sizes and what is already on this computer. \
            It changes nothing on this computer, and asks Hugging Face for the repo's file list. \
            To download a version, pass `owner/repo:QUANT` to start_download.",
        tag: Tag::Finding,
        marks: Marks::READ,
        path: REPO_PATH,
        query: &[],
        headers: &[TOKEN_PARAMETER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The repo's versions.",
            content: Content::Json {
                schema: schema::<VersionList>,
                example: include_str!("examples/list_model_versions.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static README: Route = Route {
    method: "GET",
    pattern: "/admin/hf/model/{owner}/{name}/readme",
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: model_card,
    lists_problems: false,
    doc: Operation {
        id: "get_model_readme",
        description: "Gives a Hugging Face repo's model card, its README, as Markdown cut at 1 MiB. \
            It changes nothing on this computer. \
            A repo with no model card gets 404 with an empty body. \
            For the repo's files and sizes, use get_hugging_face_model instead.",
        tag: Tag::Finding,
        marks: Marks::READ,
        path: REPO_PATH,
        query: &[],
        headers: &[TOKEN_PARAMETER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The model card.",
            content: Content::Text {
                media: "text/markdown",
                example: "# Qwen3-8B-GGUF\n",
            },
        }],
    },
};

/// Hugging Face with the token the request uses (S-17.5), through the
/// shared client, or S-17.5's 400.
fn hub_for(hf: &Hf, parts: &Parts) -> Result<Hub, ApiError> {
    let token = hf.token(&parts.headers, parts.extensions.get::<Credential>())?;
    Ok(hf.hub(token.as_deref()))
}

/// The route's `owner` and `name`, as they appear in the path.
fn owner_and_name(parts: &Parts) -> (String, String) {
    let params = parts.extensions.get::<Params>();
    let piece = |name: &str| {
        params
            .and_then(|params| params.get(name))
            .unwrap_or_default()
            .to_owned()
    };
    (piece("owner"), piece("name"))
}

/// `GET /admin/hf/search`: Hugging Face's search, passed back (S-17.13).
fn hf_search(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let query = search::hub_query(parts.uri.query().unwrap_or_default());
    let hub = query.and_then(|query| Ok((query, hub_for(&gate.hf, &parts)?)));
    Box::pin(async move {
        let (query, hub) = match hub {
            Ok(found) => found,
            Err(error) => return error.into_response(),
        };
        let mut url = format!("{}/api/models", hub.base());
        if !query.is_empty() {
            url = format!("{url}?{query}");
        }
        pass_on(&hub, &url, gate.hf.limit, MAX_BODY, Purpose::Search).await
    })
}

/// `GET /admin/hf/model/{owner}/{name}`: Hugging Face's model page with
/// its files' sizes, passed back (S-17.14).
fn model_page(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let (owner, name) = owner_and_name(&parts);
    let hub = names::model_page(&owner, &name).and_then(|()| hub_for(&gate.hf, &parts));
    Box::pin(async move {
        let hub = match hub {
            Ok(hub) => hub,
            Err(error) => return error.into_response(),
        };
        let url = format!(
            "{}/api/models/{}/{}?blobs=true",
            hub.base(),
            encode_part(&owner),
            encode_part(&name)
        );
        pass_on(&hub, &url, gate.hf.limit, MAX_BODY, Purpose::ModelPage).await
    })
}

/// `GET /admin/hf/model/{owner}/{name}/readme`: the repo's model card
/// (S-17.14).
fn model_card(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let (owner, name) = owner_and_name(&parts);
    let hub = names::model_page(&owner, &name).and_then(|()| hub_for(&gate.hf, &parts));
    Box::pin(async move {
        let hub = match hub {
            Ok(hub) => hub,
            Err(error) => return error.into_response(),
        };
        let url = format!(
            "{}/{}/{}/raw/main/README.md",
            hub.base(),
            encode_part(&owner),
            encode_part(&name)
        );
        readme::card(&hub, &url, gate.hf.limit, readme::MAX_CARD).await
    })
}

/// `GET /admin/hf/model/{owner}/{name}/versions`: the repo's versions
/// (S-17.17).
fn version_list(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let (owner, name) = owner_and_name(&parts);
    // A refused token is read again without it (S-17.6).
    let hub = names::version_list(&owner, &name)
        .and_then(|()| hub_for(&gate.hf, &parts))
        .map(|hub| hub.retrying(Retry::Load));
    Box::pin(async move {
        let hub = match hub {
            Ok(hub) => hub,
            Err(error) => return error.into_response(),
        };
        let repo = format!("{owner}/{name}");
        // S-17.3's limits: 15 seconds to connect, 60 for each read.
        let files = match list::list(&hub, &owner, &name).await {
            Ok(files) => files,
            Err(error) => return list_refused(&repo, &error).into_response(),
        };
        if let Err(reason) = versions::within_bounds(&repo, &files) {
            return lookup_failed(&repo, &reason).into_response();
        }
        let repo_dir = gate.hf.models_dir.join(&owner).join(&name);
        let key = (repo.to_ascii_lowercase(), files.clone());
        let work_repo = repo.clone();
        let cache = gate.hf.cache.clone();
        let outcome = gate
            .hf
            .disk
            .run(key, WAIT, move || {
                let copies = Copies::read(&repo_dir).with_cache(cache.as_deref(), &owner, &name);
                versions::versions(&work_repo, &files, &copies)
            })
            .await;
        match outcome {
            Outcome::Done(listed) => json(
                StatusCode::OK,
                serde_json::to_vec(&listed).unwrap_or_default(),
            ),
            Outcome::Failed(reason) => disk_failed(&repo, &reason),
            Outcome::TimedOut => disk_failed(
                &repo,
                &format!(
                    "the models folder did not answer within {} seconds",
                    WAIT.as_secs()
                ),
            ),
        }
    })
}

/// 502 `model_lookup_failed` for `repo` with `reason` (S-17.17).
fn lookup_failed(repo: &str, reason: &str) -> ApiError {
    tracing::warn!("Could not list the versions of {repo}: {reason}");
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        ErrorType::Server,
        "model_lookup_failed",
        format!("Could not list the versions of {repo}: {reason}"),
    )
}

/// 500 `blocking_task_failed`: the models folder could not be looked at.
fn disk_failed(repo: &str, reason: &str) -> Response {
    let message = format!("looking for the versions of {repo} on the computer failed: {reason}");
    tracing::error!("{message}");
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        ErrorType::Server,
        "blocking_task_failed",
        message,
    )
    .into_response()
}

/// S-17.17's answer when the file list of `repo` could not be read,
/// reading Hugging Face's refusal as its own client does.
pub(super) fn list_refused(repo: &str, error: &ListError) -> ApiError {
    let ListError::Refused {
        status,
        error_code,
        error_message,
    } = error
    else {
        return lookup_failed(repo, &error.text(repo, Advice::Settings));
    };
    let code = error_code.as_deref();
    let message = format!("Hugging Face answered {} for {repo}", status.as_u16());
    let not_found = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            ErrorType::InvalidRequest,
            "model_not_found",
            message.clone(),
        )
    };
    let denied = || {
        ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorType::InvalidRequest,
            "model_access_denied",
            message.clone(),
        )
    };
    let refused_token =
        error_message.as_deref() == Some("Invalid credentials in Authorization header");
    match status.as_u16() {
        _ if matches!(code, Some("RevisionNotFound" | "EntryNotFound")) => not_found(),
        _ if code == Some("GatedRepo") => denied(),
        _ if code == Some("RepoNotFound") => not_found(),
        401 if !refused_token => not_found(),
        403 => denied(),
        client @ 400..=499 => ApiError::new(
            StatusCode::from_u16(client).unwrap_or(StatusCode::BAD_REQUEST),
            ErrorType::InvalidRequest,
            "upstream_client_error",
            message,
        ),
        _ => lookup_failed(repo, &error.text(repo, Advice::Settings)),
    }
}
