//! Tool and reply schemas made safe for llama-server's grammar engine
//! (S-5.17): a `pattern` that does not start with `^` and end with `$` is
//! removed, as are repetition limits above what the engine takes. The
//! change is made on the caller's copy, at every level the schema's own
//! keywords lead to; `default`, `examples` and every other keyword are
//! never touched.

use serde_json::{Map, Value};

/// Keywords whose value is an object of schemas.
const SCHEMA_MAPS: [&str; 5] = [
    "properties",
    "patternProperties",
    "$defs",
    "definitions",
    "dependentSchemas",
];

/// Keywords whose value is one schema (followed when an object); S-5.18
/// uses the same list.
pub(super) const ONE_SCHEMA: [&str; 11] = [
    "additionalProperties",
    "contains",
    "contentSchema",
    "if",
    "then",
    "else",
    "items",
    "not",
    "propertyNames",
    "unevaluatedItems",
    "unevaluatedProperties",
];

/// Keywords whose value is a list of schemas (each followed).
const SCHEMA_LISTS: [&str; 5] = ["allOf", "anyOf", "oneOf", "prefixItems", "items"];

/// The limits and the largest value each may have (S-5.17), and the
/// pairs (smallest, largest) that must not cross.
const LIMITS: [(&str, f64); 4] = [
    ("maxItems", 1997.0),
    ("maxLength", 1999.0),
    ("minItems", 2000.0),
    ("minLength", 1999.0),
];
const PAIRS: [(&str, &str); 2] = [("minItems", "maxItems"), ("minLength", "maxLength")];

/// Makes `schema` and every schema inside it safe (S-5.17).
pub(super) fn safe(schema: &mut Value) {
    let Value::Object(object) = schema else {
        return;
    };
    pattern(object);
    limits(object);
    for key in SCHEMA_MAPS {
        if let Some(Value::Object(map)) = object.get_mut(key) {
            map.values_mut().for_each(safe);
        }
    }
    for key in ONE_SCHEMA {
        if let Some(inner @ Value::Object(_)) = object.get_mut(key) {
            safe(inner);
        }
    }
    for key in SCHEMA_LISTS {
        if let Some(Value::Array(items)) = object.get_mut(key) {
            items.iter_mut().for_each(safe);
        }
    }
}

/// Keeps `pattern` only when it is a string from `^` to `$`.
fn pattern(object: &mut Map<String, Value>) {
    let drop = matches!(object.get("pattern"),
        Some(Value::String(text)) if !(text.starts_with('^') && text.ends_with('$')));
    if drop {
        object.shift_remove("pattern");
    }
}

/// Removes limits above their largest value, then a minimum above its
/// maximum together with that maximum.
fn limits(object: &mut Map<String, Value>) {
    for (key, largest) in LIMITS {
        if number(object, key).is_some_and(|value| value > largest) {
            object.shift_remove(key);
        }
    }
    for (least, most) in PAIRS {
        if let (Some(low), Some(high)) = (number(object, least), number(object, most))
            && low > high
        {
            object.shift_remove(least);
            object.shift_remove(most);
        }
    }
}

/// `key`'s value when it is a number.
fn number(object: &Map<String, Value>, key: &str) -> Option<f64> {
    object.get(key).and_then(Value::as_f64)
}

#[cfg(test)]
#[path = "schema-tests.rs"]
mod tests;
