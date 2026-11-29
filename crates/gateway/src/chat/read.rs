//! How the checks read whole numbers and booleans (S-5.6): a whole number
//! is a JSON integer, a number with no fractional part, `true` or `false`,
//! or text holding only digits (an optional sign, spaces around ignored);
//! a boolean is `true` or `false`, the numbers 0 or 1, or one of the texts
//! S-5.6 lists, in any letter case, spaces around ignored. The reasons are
//! the Gateway's own; the caller puts the field's path before them.

use serde_json::Value;

/// The reason for a number with a fractional part.
pub(super) const FRACTION: &str = "must be a whole number, not a fraction";

/// The reason for anything else that is not a whole number.
pub(super) const NOT_WHOLE: &str = "must be a whole number";

/// The reason for a value that is not a boolean.
pub(super) const NOT_BOOLEAN: &str = "must be true or false";

/// The texts that are booleans, false ones first.
const FALSE_TEXTS: [&str; 6] = ["0", "off", "f", "false", "n", "no"];
const TRUE_TEXTS: [&str; 6] = ["1", "on", "t", "true", "y", "yes"];

/// `value` as a whole number, or the reason it is not one. A number too
/// large for `i64` counts as `i64::MAX` (or `i64::MIN` below zero): only
/// its side of any limit matters.
pub(super) fn whole(value: &Value) -> Result<i64, &'static str> {
    match value {
        Value::Bool(flag) => Ok(i64::from(*flag)),
        Value::Number(number) => {
            if let Some(n) = number.as_i64() {
                return Ok(n);
            }
            if number.as_u64().is_some() {
                return Ok(i64::MAX);
            }
            match number.as_f64() {
                Some(float) if float.fract() != 0.0 => Err(FRACTION),
                Some(float) if float.abs() < 1e15 => {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "a whole number well inside i64's range"
                    )]
                    let n = float as i64;
                    Ok(n)
                }
                Some(float) if float > 0.0 => Ok(i64::MAX),
                Some(_) => Ok(i64::MIN),
                None => Err(NOT_WHOLE),
            }
        }
        Value::String(text) => whole_text(text.trim()).ok_or(NOT_WHOLE),
        _ => Err(NOT_WHOLE),
    }
}

/// Text holding only digits with an optional sign, as a number; too large
/// to hold counts as far beyond any limit.
fn whole_text(text: &str) -> Option<i64> {
    let (negative, digits) = match text.strip_prefix(['-', '+']) {
        Some(digits) => (text.starts_with('-'), digits),
        None => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let n = digits.parse::<i64>().unwrap_or(i64::MAX);
    Some(if negative { -n } else { n })
}

/// `value` as a boolean, or the reason it is not one.
pub(super) fn boolean(value: &Value) -> Result<bool, &'static str> {
    match value {
        Value::Bool(flag) => Ok(*flag),
        Value::Number(number) => match (number.as_u64(), number.as_f64()) {
            (Some(0), _) => Ok(false),
            (Some(1), _) => Ok(true),
            (None, Some(n)) if n.abs() < f64::EPSILON => Ok(false),
            (None, Some(n)) if (n - 1.0).abs() < f64::EPSILON => Ok(true),
            _ => Err(NOT_BOOLEAN),
        },
        Value::String(text) => {
            let text = text.trim().to_ascii_lowercase();
            if FALSE_TEXTS.contains(&text.as_str()) {
                Ok(false)
            } else if TRUE_TEXTS.contains(&text.as_str()) {
                Ok(true)
            } else {
                Err(NOT_BOOLEAN)
            }
        }
        _ => Err(NOT_BOOLEAN),
    }
}

#[cfg(test)]
#[path = "read-tests.rs"]
mod tests;
