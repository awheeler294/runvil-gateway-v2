//! The number of answers, `n`, read on every chat right after its body
//! (S-5.2, S-5.6; [`answers`], read by [`super::super::read`]), and S-16.9's checks on a chat to an online
//! model once it is chosen, in order: `logprobs` and `top_logprobs`
//! (S-5.10), the key (S-3.7), `n` above 1, content parts the Gateway does
//! not know (S-5.8), and the model's kind (S-16.5). The first problem is
//! the answer, and nothing is sent before all pass. Local chats get the
//! checks after `n` with feature 15 (decision 430, as changed by 439); a
//! chat's token count checks content parts first of all (S-4.5).

use axum::http::StatusCode;
use serde_json::{Map, Number, Value};

use super::super::read::whole;
use crate::http::error::{ApiError, ErrorType};
use crate::settings::online::{OnlineModel, Protocol};

/// The most answers `n` may ask for (S-5.2).
const MOST_ANSWERS: i64 = 128;

/// The content part types the Gateway knows (S-5.8).
const KNOWN_PARTS: [&str; 8] = [
    "text",
    "image_url",
    "video_url",
    "input_audio",
    "input_document",
    "reasoning",
    "image_generation_call",
    "compaction",
];

/// The 404 for a model that does not exist (S-4.1).
pub(super) fn not_found(name: &str) -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        ErrorType::InvalidRequest,
        "model_not_found",
        format!("The model `{name}` does not exist."),
    )
}

/// Reads `request`'s `n` (S-5.2) and writes it back as a plain whole
/// number; the refusal when it is not one from 1 to 128.
pub(crate) fn count(request: &mut Map<String, Value>) -> Result<(), ApiError> {
    if let Some(n) = answers(request.get("n"))? {
        request.insert("n".to_owned(), Value::Number(Number::from(n)));
    }
    Ok(())
}

/// Checks `request` (its `n` already read by [`count`]) for `model`,
/// `keyless` when the caller has neither the key nor the cookie.
pub(super) fn check(
    request: &Map<String, Value>,
    model: &OnlineModel,
    keyless: bool,
) -> Result<(), ApiError> {
    let n = request.get("n").and_then(Value::as_i64);
    if !matches!(
        request.get("logprobs"),
        None | Some(Value::Null | Value::Bool(false))
    ) {
        return Err(unsupported(
            "logprobs is not supported for chat completions.",
            None,
        ));
    }
    if !matches!(request.get("top_logprobs"), None | Some(Value::Null)) {
        return Err(unsupported(
            "top_logprobs is not supported for chat completions.",
            None,
        ));
    }
    if keyless {
        return Err(needs_the_key());
    }
    if n.is_some_and(|n| n > 1) {
        return Err(unsupported(
            "n > 1 is not supported for external provider chat completions.",
            Some("n"),
        ));
    }
    unknown_parts(request)?;
    kind(model, "chat")
}

/// The checks on a request passed on as it is (`path`: old-style
/// completions and Responses to `openai` connections, Anthropic Messages
/// and their count to `anthropic` ones, the protocol `wanted`) to `model`
/// on a connection of `protocol`, in order: the key (S-3.7), the route
/// (S-16.4) and the model's kind (S-16.5). The key comes first, so a
/// keyless caller learns nothing more about online models.
pub(super) fn check_passed(
    path: &str,
    model: &OnlineModel,
    (protocol, wanted): (Protocol, Protocol),
    keyless: bool,
) -> Result<(), ApiError> {
    if keyless {
        return Err(needs_the_key());
    }
    if protocol != wanted {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            ErrorType::InvalidRequest,
            "route_unsupported",
            format!(
                "`{path}` is not available for the online model `{}`",
                model.name
            ),
        ));
    }
    // Embeddings need an embedding model, rerank a classifier, every
    // other route a chat model.
    let wanted = match path.rsplit('/').next() {
        Some("embeddings") => "embedding",
        Some("rerank") => "classifier",
        _ => "chat",
    };
    kind(model, wanted)
}

/// The refusal of a model whose kind is not `wanted` (S-16.5).
fn kind(model: &OnlineModel, wanted: &str) -> Result<(), ApiError> {
    if model.kind == wanted {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "kind_mismatch",
        format!(
            "The model `{}` is a {} model; this route needs a {wanted} model.",
            model.name, model.kind
        ),
    ))
}

/// The number of answers `n` asks for, `None` when missing or `null`
/// (S-5.2), read as a whole number as S-5.6 says ([`whole`]).
fn answers(value: Option<&Value>) -> Result<Option<i64>, ApiError> {
    let refused = |reason: &str| Err(ApiError::malformed(format!("n: {reason}")).with_param("n"));
    let n = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(value) => match whole(value) {
            Ok(n) => n,
            Err(reason) => return refused(reason),
        },
    };
    if n < 1 {
        return refused("must be at least 1");
    }
    if n > MOST_ANSWERS {
        return refused("must be at most 128");
    }
    Ok(Some(n))
}

/// S-3.7's refusal of a keyless request naming an online model.
pub(crate) fn needs_the_key() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        ErrorType::Authentication,
        "unauthorized",
        "Online models need the Gateway's API key: send Authorization: Bearer <key>.",
    )
}

/// The refusal of the first content part, in message order, whose `type`
/// is a string the Gateway does not know (S-5.8): on an online chat and on
/// a chat's token count.
pub(crate) fn unknown_parts(request: &Map<String, Value>) -> Result<(), ApiError> {
    match unknown_part(request) {
        Some(kind) => Err(unsupported(
            &format!("Message content parts of type '{kind}' are not supported."),
            Some("messages"),
        )),
        None => Ok(()),
    }
}

/// The first content part, in message order, whose `type` is a string the
/// Gateway does not know (S-5.8).
fn unknown_part(request: &Map<String, Value>) -> Option<String> {
    request
        .get("messages")?
        .as_array()?
        .iter()
        .filter_map(|message| message.get("content")?.as_array())
        .flatten()
        .filter_map(|part| part.get("type")?.as_str())
        .find(|kind| !KNOWN_PARTS.contains(kind))
        .map(str::to_owned)
}

/// A 400 `unsupported_parameter` with `message`, naming `param`.
pub(in crate::chat) fn unsupported(message: &str, param: Option<&'static str>) -> ApiError {
    let error = ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "unsupported_parameter",
        message.to_owned(),
    );
    match param {
        Some(param) => error.with_param(param),
        None => error,
    }
}
