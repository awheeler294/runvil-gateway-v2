//! The routes the loads sign up: `POST /admin/load-model` (S-10.5),
//! `POST /admin/unload-model` (S-10.8) and `GET /admin/load-progress`
//! (S-10.22), for holders of the key or the sign-in cookie (S-3.6), from
//! other computers too (S-3.4). Programs holding the key are shown a model
//! named by its location as its location code, and no paths in a load's
//! error (S-3.9, S-3.10).

use std::sync::Arc;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;
use serde_json::{Value, json};

use super::Loads;
use crate::auth::query_value;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType, json as answer};
use crate::http::registry::{Access, Credential, ROUTES, Route};
use crate::library::hide::hide_paths;
use crate::llama::models::{LoadProgress, State};

/// The largest body read: S-2.29's default of 64 MiB.
const BODY_LIMIT: usize = 64 * 1024 * 1024;

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LOAD_MODEL: Route = Route {
    method: "POST",
    pattern: "/admin/load-model",
    access: Access::KeyOrCookie,
    handler: load_model,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static UNLOAD_MODEL: Route = Route {
    method: "POST",
    pattern: "/admin/unload-model",
    access: Access::KeyOrCookie,
    handler: unload_model,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LOAD_PROGRESS: Route = Route {
    method: "GET",
    pattern: "/admin/load-progress",
    access: Access::KeyOrCookie,
    handler: load_progress,
};

/// A load or unload body (S-10.5, S-10.8): its `model`, and each of
/// `flags` (`true` or `false`, `false` when left out). Other fields are
/// ignored.
pub(crate) fn parse(bytes: &[u8], flags: &[&str]) -> Result<(String, Vec<bool>), ApiError> {
    let expected =
        |detail: &str| ApiError::malformed(format!("expected {{\"model\": \"<name>\"}}: {detail}"));
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| expected(&error.to_string()))?;
    let Value::Object(object) = value else {
        return Err(expected("the body is not a JSON object"));
    };
    let model = match object.get("model") {
        Some(Value::String(model)) => model.clone(),
        Some(_) => return Err(expected("`model` is not a string")),
        None => return Err(expected("`model` is missing")),
    };
    let mut values = Vec::with_capacity(flags.len());
    for flag in flags {
        match object.get(*flag) {
            None => values.push(false),
            Some(Value::Bool(value)) => values.push(*value),
            Some(_) => {
                return Err(ApiError::malformed(format!(
                    "`{flag}` must be true or false"
                )));
            }
        }
    }
    Ok((model, values))
}

/// The request's body, and whether it came with the sign-in cookie.
async fn read(request: Request) -> Result<(Vec<u8>, bool), ApiError> {
    let cookie = request.extensions().get::<Credential>() == Some(&Credential::Cookie);
    let bytes = axum::body::to_bytes(request.into_body(), BODY_LIMIT)
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                ErrorType::InvalidRequest,
                "request_too_large",
                format!(
                    "request body is larger than {} MB (server.max_request_mb)",
                    BODY_LIMIT / (1024 * 1024)
                ),
            )
        })?;
    Ok((bytes.to_vec(), cookie))
}

/// `value` as a JSON answer with 200.
fn ok(value: &Value) -> Response {
    answer(
        StatusCode::OK,
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// `POST /admin/load-model` (S-10.5).
fn load_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let loads: &Arc<Loads> = &gate.loads;
        let loaded = async {
            let (bytes, cookie) = read(request).await?;
            let (model, flags) = parse(&bytes, &["reload", "keep_loaded", "allow_partial_fit"])?;
            let reload = flags.first().copied().unwrap_or_default();
            let loaded = loads.load(&model, reload, cookie).await?;
            Ok::<_, ApiError>(json!({
                "status": "loaded",
                "model": loads.shown(&loaded.name, cookie),
                "evicted": loaded.evicted,
                "context": loaded.context,
                "max_context": null,
            }))
        };
        match loaded.await {
            Ok(body) => ok(&body),
            Err(error) => error.into_response(),
        }
    })
}

/// `POST /admin/unload-model` (S-10.8).
fn unload_model(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let loads: &Arc<Loads> = &gate.loads;
        let unloaded = async {
            let (bytes, cookie) = read(request).await?;
            let (model, flags) = parse(&bytes, &["force"])?;
            let force = flags.first().copied().unwrap_or_default();
            let (name, was_loaded) = loads.unload(&model, force).await?;
            Ok::<_, ApiError>(json!({
                "status": "unloaded",
                "model": loads.shown(&name, cookie),
                "was_loaded": was_loaded,
            }))
        };
        match unloaded.await {
            Ok(body) => ok(&body),
            Err(error) => error.into_response(),
        }
    })
}

/// `fraction` (S-10.22): 1.0 when ready; else the share of the total
/// loaded, at most 1.0, when the total is known.
pub(crate) fn fraction(progress: &LoadProgress) -> Option<f64> {
    if progress.state == State::Ready {
        return Some(1.0);
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a share of the bytes needs no more precision than f64 has"
    )]
    let share = (progress.total > 0).then(|| progress.loaded as f64 / progress.total as f64);
    share.map(|share| share.min(1.0))
}

/// `GET /admin/load-progress?model=` (S-10.22).
fn load_progress(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    let (parts, _) = request.into_parts();
    let paths = parts.extensions.get::<Credential>() == Some(&Credential::Cookie);
    let given = query_value(parts.uri.query().unwrap_or_default(), "model")
        .filter(|model| !model.is_empty());
    Box::pin(async move {
        let loads: &Arc<Loads> = &gate.loads;
        match loads.progress(given.as_deref()).await {
            Ok((name, progress)) => {
                let progress = progress.unwrap_or(LoadProgress {
                    state: State::Unloaded,
                    error: None,
                    loaded: 0,
                    total: 0,
                });
                let error = if paths {
                    progress.error.clone()
                } else {
                    progress.error.as_deref().map(hide_paths)
                };
                ok(&json!({
                    "model": loads.shown(&name, paths),
                    "phase": progress.state.name(),
                    "bytes_loaded": progress.loaded,
                    "bytes_total": progress.total,
                    "fraction": fraction(&progress),
                    "error": error,
                }))
            }
            Err(error) => error.into_response(),
        }
    })
}

#[cfg(test)]
#[path = "routes-tests.rs"]
mod tests;
