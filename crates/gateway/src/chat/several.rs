//! Several answers to one chat to a local model (S-5.27 to S-5.30): with
//! `n` above 1 (S-5.2; the refusals are S-5.11's) each answer is its own
//! ordinary request to the model server with no `n`, asked one after
//! another, and the replies are joined into one (S-5.29).
//!
//! Not built yet: the "too long" handling and shortening of the first
//! answer, and the later answers' reuse of its shortened conversation
//! (S-5.27), which wait on section 8's shortening (feature 18); cancelling
//! and the list of replies in progress (S-5.30), which wait on feature 18
//! too.

use axum::body::Body;
use axum::http::HeaderValue;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::Response;
use serde_json::{Map, Value};

use super::{Ask, relayed, upstream};
use crate::http::Gate;
use crate::http::error::ApiError;

/// The seed value that means "random" (S-5.15).
const RANDOM: i128 = 4_294_967_295;

/// The most a plain answer may be, as the reply of one model server.
const LIMIT: usize = 64 << 20;

/// How many answers `request` asks for: its `n` (S-5.2 wrote it back as a
/// plain whole number), else 1.
pub(super) fn wanted(request: &Map<String, Value>) -> u64 {
    request.get("n").and_then(Value::as_u64).unwrap_or(1)
}

/// The `seed` of answer `index` (counting from 0) when the request's own is
/// `seed` (S-5.28): the first as sent, a random one always the same, else
/// the 32-bit value plus `index`, modulo 4294967295.
pub(super) fn seed_of(seed: &Value, index: u64) -> Value {
    let Some(whole) = super::body::whole(seed) else {
        return seed.clone();
    };
    let bits = whole.rem_euclid(1 << 32);
    if index == 0 || bits == RANDOM {
        return seed.clone();
    }
    let next = (bits + i128::from(index)) % RANDOM;
    Value::from(u64::try_from(next).unwrap_or(0))
}

/// The reply made of `answers` (S-5.29), or `None` when one has no choice.
pub(super) fn combine(answers: &[Value]) -> Option<Value> {
    let mut reply = answers.first()?.clone();
    let mut choices = Vec::new();
    for (index, answer) in answers.iter().enumerate() {
        let mut choice = answer.get("choices")?.as_array()?.first()?.clone();
        choice
            .as_object_mut()?
            .insert("index".to_owned(), Value::from(index));
        choices.push(choice);
    }
    let count = |answer: &Value, key: &str| {
        answer
            .get("usage")
            .and_then(|usage| usage.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let prompt = answers
        .iter()
        .map(|answer| count(answer, "prompt_tokens"))
        .rfind(|tokens| *tokens > 0)
        .unwrap_or(0);
    let completion: u64 = answers
        .iter()
        .map(|answer| count(answer, "completion_tokens"))
        .sum();
    let mut usage = Map::new();
    usage.insert("prompt_tokens".to_owned(), Value::from(prompt));
    usage.insert("completion_tokens".to_owned(), Value::from(completion));
    usage.insert("total_tokens".to_owned(), Value::from(prompt + completion));
    if let Some(details) = reply
        .get("usage")
        .and_then(|usage| usage.get("prompt_tokens_details"))
    {
        usage.insert("prompt_tokens_details".to_owned(), details.clone());
    }
    let object = reply.as_object_mut()?;
    object.insert("choices".to_owned(), Value::Array(choices));
    object.insert("usage".to_owned(), Value::Object(usage));
    object.remove("timings");
    Some(reply)
}

/// The answers to `request`, `wanted` of them, as one reply (S-5.27). An
/// error reply to any answer is the whole reply (S-5.30).
pub(super) async fn answer(
    gate: &Gate,
    name: &str,
    request: &Map<String, Value>,
) -> Result<Response, ApiError> {
    let cut = || {
        upstream::transport(
            &format!("llama-server for model {name}"),
            "its reply was cut off",
        )
    };
    let mut answers = Vec::new();
    let mut first = None;
    for index in 0..wanted(request) {
        let mut asked = request.clone();
        asked.remove("n");
        if let Some(seed) = request.get("seed").filter(|seed| !seed.is_null()) {
            asked.insert("seed".to_owned(), seed_of(seed, index));
        }
        let response = relayed(gate, name, Ask::Chat(&asked)).await?;
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, LIMIT).await.map_err(|_| cut())?;
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(json) if parts.status.is_success() && json.get("choices").is_some() => {
                answers.push(json);
                first.get_or_insert(parts);
            }
            // An error, or anything that is not a chat reply, is the whole
            // reply.
            _ => return Ok(Response::from_parts(parts, Body::from(bytes))),
        }
    }
    let (Some(mut parts), Some(reply)) = (first, combine(&answers)) else {
        return Err(cut());
    };
    parts.headers.remove(CONTENT_LENGTH);
    parts
        .headers
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Ok(Response::from_parts(parts, Body::from(reply.to_string())))
}

#[cfg(test)]
#[path = "several-tests.rs"]
mod tests;
