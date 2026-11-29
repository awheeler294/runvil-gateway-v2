//! Picture links in an Anthropic token count (S-14.12): a count fetches
//! nothing, yet a link must never reach the model server, which would
//! fetch it. Every object whose `source` is a `url` one, and every
//! `image_url` key, whatever the object's own `type`, in `system` and in
//! every turn and nested list (tool results, documents, search results, any
//! other), in order: a `data:` link or bare base64 (S-14.13) stays; an
//! `https` link becomes a 1×1 PNG, fetching nothing; any other scheme is
//! refused. `base64` sources stay. The checks before a load (S-14.5,
//! S-14.8, S-14.9) are feature 19's.

use serde_json::{Map, Value, json};

use crate::http::error::ApiError;

/// A 1×1 PNG, as base64.
pub(super) const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

/// How many characters of a link are read for bare base64 (S-14.13).
const BARE_HEAD: usize = 64;

/// The most characters of a link's scheme kept (S-14.13).
const SCHEME_LIMIT: usize = 16;

/// Swaps every `https` picture link of `request`'s `system` and messages
/// for the pixel; the refusal of a link with another scheme.
pub(super) fn swapped(request: &mut Map<String, Value>) -> Result<(), ApiError> {
    for field in ["system", "messages"] {
        if let Some(value) = request.get_mut(field) {
            walk(value)?;
        }
    }
    Ok(())
}

/// Swaps the links of `value` and of everything inside it, in order.
fn walk(value: &mut Value) -> Result<(), ApiError> {
    match value {
        Value::Array(items) => items.iter_mut().try_for_each(walk),
        Value::Object(object) => {
            // By shape, whatever the object's own `type` (the review's fix).
            image(object)?;
            image_url(object)?;
            object.values_mut().try_for_each(walk)
        }
        _ => Ok(()),
    }
}

/// An object whose `source` is a `url` one (an Anthropic image block, or
/// any other): an `https` link becomes the pixel's `base64` source.
fn image(block: &mut Map<String, Value>) -> Result<(), ApiError> {
    let Some(source) = block.get_mut("source") else {
        return Ok(());
    };
    if source.get("type").and_then(Value::as_str) != Some("url") {
        return Ok(());
    }
    let Some(link) = source.get("url").and_then(Value::as_str) else {
        return Ok(());
    };
    if swap(link)? {
        *source = json!({"type": "base64", "media_type": "image/png", "data": PIXEL});
    }
    Ok(())
}

/// An object with an `image_url` key (OpenAI's style: a string or an
/// object with `url`): an `https` link becomes the pixel as a data link.
fn image_url(block: &mut Map<String, Value>) -> Result<(), ApiError> {
    let slot = match block.get_mut("image_url") {
        Some(Value::Object(inner)) => inner.get_mut("url"),
        other => other,
    };
    let Some(slot) = slot else {
        return Ok(());
    };
    let Some(link) = slot.as_str() else {
        return Ok(());
    };
    if swap(link)? {
        *slot = Value::String(format!("data:image/png;base64,{PIXEL}"));
    }
    Ok(())
}

/// Whether `link` is to be swapped for the pixel (`https`); `false` for a
/// data link or bare base64; the refusal of any other scheme.
fn swap(link: &str) -> Result<bool, ApiError> {
    match scheme(link).as_deref() {
        None | Some("data") => Ok(false),
        Some("https") => Ok(true),
        Some(other) => Err(ApiError::malformed(format!(
            "Unsupported image URL scheme ('{other}:'). Send the image over https, or as a base64 data URL."
        ))),
    }
}

/// `link`'s scheme in lower case, as S-14.13 reads it; `None` for bare
/// base64.
fn scheme(link: &str) -> Option<String> {
    let link =
        link.trim_start_matches(|character: char| character.is_control() || character == ' ');
    let head: String = link.chars().take(BARE_HEAD).collect();
    let bare = !head.contains(':')
        && head
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "+/=_- ".contains(character));
    if bare {
        return None;
    }
    let scheme = link.split(':').next().unwrap_or_default();
    Some(
        scheme
            .chars()
            .take(SCHEME_LIMIT)
            .collect::<String>()
            .to_lowercase(),
    )
}

#[cfg(test)]
#[path = "swap-tests.rs"]
mod tests;
