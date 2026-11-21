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

use super::upstream::{MAX_BODY, Purpose, pass_on};
use super::{Hf, names, readme, search, versions};
use crate::download::hub::{Hub, encode_part};
use crate::download::list::{self, ListError};
use crate::download::record::Copies;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json};
use crate::http::registry::{Access, Credential, Params, ROUTES, Route};
use crate::library::WAIT;
use crate::library::shared::Outcome;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SEARCH: Route = Route {
    method: "GET",
    pattern: "/admin/hf/search",
    access: Access::ThisComputerKeyOrCookie,
    handler: hf_search,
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
    handler: model_page,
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
    handler: version_list,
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
    handler: model_card,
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
    let hub = names::version_list(&owner, &name).and_then(|()| hub_for(&gate.hf, &parts));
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
        let outcome = gate
            .hf
            .disk
            .run(key, WAIT, move || {
                versions::versions(&work_repo, &files, &Copies::read(&repo_dir))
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
        return lookup_failed(repo, &error.text(repo));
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
        _ => lookup_failed(repo, &error.text(repo)),
    }
}
