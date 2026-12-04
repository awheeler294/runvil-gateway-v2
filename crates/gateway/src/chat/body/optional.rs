//! Nested optional keys accepted in any order (S-5.18): llama-server takes
//! a nested object's optional keys only in the order they are declared, so
//! in a tool's `function.parameters` a nested object with two or more
//! optional keys is made to accept any object, by an `anyOf` that starts
//! with one that does. The top level, `allOf` parts and definitions are
//! never changed themselves (the place that uses them is); running the
//! rule twice changes nothing more.

use serde_json::{Map, Value, json};

use super::schema::ONE_SCHEMA;

/// Keywords whose value is an object of schemas that sit in a nested place.
const NESTED_MAPS: [&str; 3] = ["properties", "patternProperties", "dependentSchemas"];

/// Keywords whose value is an object of schemas that are only definitions.
const DEFINITIONS: [&str; 2] = ["$defs", "definitions"];

/// Keywords a `$ref`, `anyOf` or `oneOf` schema keeps when wrapped.
const KEPT: [&str; 6] = [
    "description",
    "nullable",
    "title",
    "type",
    "properties",
    "required",
];

/// What a schema for another type of a type list does without: the
/// object-only keywords, then the annotations.
const DROPPED: [&str; 19] = [
    "additionalProperties",
    "dependentRequired",
    "dependentSchemas",
    "maxProperties",
    "minProperties",
    "patternProperties",
    "properties",
    "propertyNames",
    "required",
    "unevaluatedProperties",
    "description",
    "title",
    "default",
    "examples",
    "deprecated",
    "readOnly",
    "writeOnly",
    "$comment",
    "nullable",
];

/// Changes `parameters` (S-5.18), the top level of a tool's schema.
pub(super) fn any_order(parameters: &mut Value) {
    let root = parameters.clone();
    walk(parameters, false, &root);
}

/// The schema every wrapped object accepts.
fn any_object() -> Value {
    json!({"type": "object", "additionalProperties": true})
}

/// Whether `object`'s `anyOf` starts with [`any_object`] already.
fn done(object: &Map<String, Value>) -> bool {
    matches!(object.get("anyOf"), Some(Value::Array(branches)) if branches.first() == Some(&any_object()))
}

/// Changes the schemas inside `node`, then `node` itself when it sits in a
/// nested place (`nested`) and counts.
fn walk(node: &mut Value, nested: bool, root: &Value) {
    let Value::Object(object) = node else {
        return;
    };
    if done(object) {
        return;
    }
    for key in NESTED_MAPS {
        each_in_map(object, key, true, root);
    }
    for key in DEFINITIONS {
        each_in_map(object, key, false, root);
    }
    for key in ONE_SCHEMA {
        if let Some(inner @ Value::Object(_)) = object.get_mut(key) {
            walk(inner, true, root);
        }
    }
    for (key, inner) in [
        ("items", true),
        ("prefixItems", true),
        ("anyOf", nested),
        ("oneOf", nested),
        ("allOf", false),
    ] {
        if let Some(Value::Array(items)) = object.get_mut(key) {
            for item in items {
                walk(item, inner, root);
            }
        }
    }
    if nested && counts(object, root, &mut Vec::new(), false) {
        let changed = wrapped(object);
        *node = changed;
    }
}

/// Walks each schema in `object`'s `key`, an object of schemas.
fn each_in_map(object: &mut Map<String, Value>, key: &str, nested: bool, root: &Value) {
    if let Some(Value::Object(map)) = object.get_mut(key) {
        for inner in map.values_mut() {
            walk(inner, nested, root);
        }
    }
}

/// Whether `schema` may be an object: no `type`, `"object"`, or a list
/// holding it.
fn may_be_object(schema: &Map<String, Value>) -> bool {
    match schema.get("type") {
        None => true,
        Some(Value::String(kind)) => kind == "object",
        Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind == "object"),
        Some(_) => false,
    }
}

/// How many keys in `properties` are not in `required`.
fn optional(schema: &Map<String, Value>) -> usize {
    let Some(Value::Object(properties)) = schema.get("properties") else {
        return 0;
    };
    let required: &[Value] = match schema.get("required") {
        Some(Value::Array(required)) => required,
        _ => &[],
    };
    properties
        .keys()
        .filter(|key| !required.iter().any(|name| name.as_str() == Some(key)))
        .count()
}

/// The schema a local `$ref` (`#/...`) of `schema` leads to, unless it was
/// followed already (`seen`).
fn target<'a>(
    schema: &Map<String, Value>,
    root: &'a Value,
    seen: &mut Vec<String>,
) -> Option<&'a Map<String, Value>> {
    let reference = schema.get("$ref")?.as_str()?;
    let pointer = reference.strip_prefix('#')?;
    if seen.iter().any(|done| done == reference) {
        return None;
    }
    seen.push(reference.to_owned());
    root.pointer(pointer)?.as_object()
}

/// Whether `schema` counts as an object with two or more optional keys:
/// by its own keys, by a `$ref` it follows (`via_ref` once one was
/// followed, which also lets a branch of `anyOf` or `oneOf` count), or by
/// the optional keys of its `allOf` parts together with its own.
fn counts(
    schema: &Map<String, Value>,
    root: &Value,
    seen: &mut Vec<String>,
    via_ref: bool,
) -> bool {
    if !may_be_object(schema) {
        return false;
    }
    if optional(schema) >= 2 || with_all_of(schema, root) >= 2 {
        return true;
    }
    if via_ref {
        for key in ["anyOf", "oneOf"] {
            if let Some(Value::Array(branches)) = schema.get(key)
                && branches
                    .iter()
                    .filter_map(Value::as_object)
                    .any(|branch| counts(branch, root, seen, true))
            {
                return true;
            }
        }
    }
    target(schema, root, seen).is_some_and(|inner| counts(inner, root, seen, true))
}

/// The optional keys of `schema` and of its `allOf` parts, references
/// followed.
fn with_all_of(schema: &Map<String, Value>, root: &Value) -> usize {
    let Some(Value::Array(parts)) = schema.get("allOf") else {
        return 0;
    };
    let mut total = optional(schema);
    for part in parts.iter().filter_map(Value::as_object) {
        let mut seen = Vec::new();
        let mut part = part;
        while let Some(next) = target(part, root, &mut seen) {
            part = next;
        }
        total += optional(part);
    }
    total
}

/// `object` made to accept any object (S-5.18, "How").
fn wrapped(object: &Map<String, Value>) -> Value {
    let mut changed = Map::new();
    if ["$ref", "anyOf", "oneOf"]
        .iter()
        .any(|key| object.contains_key(*key))
    {
        for key in KEPT {
            if let Some(value) = object.get(key) {
                changed.insert(key.to_owned(), value.clone());
            }
        }
        changed.insert(
            "anyOf".to_owned(),
            Value::Array(vec![any_object(), Value::Object(object.clone())]),
        );
        return Value::Object(changed);
    }
    changed.clone_from(object);
    let mut branches = vec![any_object()];
    if let Some(Value::Array(kinds)) = object.get("type") {
        for kind in kinds
            .iter()
            .filter(|kind| kind.as_str().is_some_and(|k| k != "object"))
        {
            let mut other = object.clone();
            for key in DROPPED {
                other.shift_remove(key);
            }
            other.insert("type".to_owned(), kind.clone());
            branches.push(Value::Object(other));
        }
    }
    changed.insert("anyOf".to_owned(), Value::Array(branches));
    Value::Object(changed)
}

#[cfg(test)]
#[path = "optional-tests.rs"]
mod tests;
