//! The search route's query (S-17.13): each known field at most once and
//! within its set, turned into Hugging Face's own query; any other field
//! is ignored. Every problem is found before anything is sent.

use crate::auth::decode;
use crate::download::hub::encode_part;
use crate::http::error::ApiError;

/// The pipeline tags a search may name (S-17.13).
const PIPELINE_TAGS: &[&str] = &[
    "text-generation",
    "feature-extraction",
    "sentence-similarity",
    "text-classification",
    "automatic-speech-recognition",
    "text-to-image",
    "text-to-speech",
];

/// The fields the route reads, in the order Hugging Face gets them, each
/// with the name Hugging Face knows it by.
const FIELDS: &[(&str, &str)] = &[
    ("q", "search"),
    ("filter", "filter"),
    ("sort", "sort"),
    ("direction", "direction"),
    ("limit", "limit"),
    ("full", "full"),
    ("pipeline_tag", "pipeline_tag"),
];

/// Whether `value` is allowed for the field `name`; `q` takes any text.
fn allowed(name: &str, value: &str) -> bool {
    match name {
        "filter" => value == "gguf",
        "sort" => matches!(value, "downloads" | "trendingScore" | "lastModified"),
        "direction" => value == "-1",
        "full" => value == "true",
        "pipeline_tag" => PIPELINE_TAGS.contains(&value),
        _ => true,
    }
}

/// The 400 for a value of `name` outside its set (S-17.13).
fn unsupported(name: &str, value: &str) -> ApiError {
    match name {
        "limit" => ApiError::malformed("limit must be an integer from 1 through 100"),
        "pipeline_tag" => ApiError::malformed(format!("unsupported pipeline_tag \"{value}\"")),
        _ => ApiError::malformed(format!("unsupported {name} value \"{value}\"")),
    }
}

/// Whether `value` is written as a whole number from 1 to 100: digits
/// only, no sign, no leading zero (S-17.13).
fn whole_number_to_100(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 3
        && !value.starts_with('0')
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<u8>().is_ok_and(|limit| limit <= 100)
}

/// Hugging Face's query for the route's `query` (without the `?`), or the
/// route's 400. A value that is not text once decoded is outside its set.
pub(super) fn hub_query(query: &str) -> Result<String, ApiError> {
    let mut given: Vec<(&str, String)> = Vec::new();
    for field in query.split('&').filter(|field| !field.is_empty()) {
        let (raw_name, raw_value) = field.split_once('=').unwrap_or((field, ""));
        let Some(name) = decode(raw_name) else {
            continue;
        };
        let Some(&(name, _)) = FIELDS.iter().find(|(known, _)| *known == name) else {
            continue;
        };
        if given.iter().any(|(seen, _)| *seen == name) {
            return Err(if name == "pipeline_tag" {
                ApiError::malformed("pipeline_tag must appear at most once")
            } else {
                ApiError::malformed(format!("duplicate query field {name}"))
            });
        }
        let value = decode(raw_value).ok_or_else(|| unsupported(name, raw_value))?;
        let good = if name == "limit" {
            whole_number_to_100(&value)
        } else {
            allowed(name, &value)
        };
        if !good {
            return Err(unsupported(name, &value));
        }
        given.push((name, value));
    }
    Ok(FIELDS
        .iter()
        .filter_map(|(name, hub_name)| {
            given
                .iter()
                .find(|(seen, _)| seen == name)
                .map(|(_, value)| format!("{hub_name}={}", encode_part(value)))
        })
        .collect::<Vec<_>>()
        .join("&"))
}

#[cfg(test)]
mod tests {
    use super::hub_query;

    fn refused(query: &str) -> String {
        hub_query(query).unwrap_err().object()["message"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn s17_13_known_fields_become_hugging_face_s_query() {
        assert_eq!(hub_query("").unwrap(), "");
        assert_eq!(
            hub_query(
                "pipeline_tag=text-generation&full=true&limit=100&direction=-1&sort=trendingScore&filter=gguf&q=qwen+3%2Fb&other=1&other=2"
            )
            .unwrap(),
            "search=qwen%203%2Fb&filter=gguf&sort=trendingScore&direction=-1&limit=100&full=true&pipeline_tag=text-generation"
        );
        assert_eq!(hub_query("limit=1&q=").unwrap(), "search=&limit=1");
    }

    #[test]
    fn s17_13_bad_fields_are_refused() {
        assert_eq!(refused("q=a&q=b"), "duplicate query field q");
        assert_eq!(refused("limit=5&limit=5"), "duplicate query field limit");
        assert_eq!(
            refused("pipeline_tag=text-generation&pipeline_tag=text-to-image"),
            "pipeline_tag must appear at most once"
        );
        assert_eq!(refused("filter=onnx"), "unsupported filter value \"onnx\"");
        assert_eq!(refused("sort=likes"), "unsupported sort value \"likes\"");
        assert_eq!(refused("direction=1"), "unsupported direction value \"1\"");
        assert_eq!(refused("full=false"), "unsupported full value \"false\"");
        assert_eq!(refused("pipeline_tag=x"), "unsupported pipeline_tag \"x\"");
        for limit in [
            "0", "101", "x", "", "1.5", "-1", "300", "+5", "005", "05", "%205", "1e2",
        ] {
            assert_eq!(
                refused(&format!("limit={limit}")),
                "limit must be an integer from 1 through 100",
                "{limit}"
            );
        }
        assert_eq!(refused("q=%FF"), "unsupported q value \"%FF\"");
    }
}
