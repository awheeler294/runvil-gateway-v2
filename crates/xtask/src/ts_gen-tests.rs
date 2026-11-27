use serde_json::json;

use super::{HEADER, generate, type_of};

#[test]
fn shapes_become_typescript_types() {
    let cases = [
        (json!({"type": "string"}), "string"),
        (
            json!({"type": ["integer", "null"], "format": "uint64"}),
            "number | null",
        ),
        (
            json!({"type": "array", "items": {"$ref": "#/components/schemas/Row"}}),
            "Row[]",
        ),
        (
            json!({"type": "array", "items": {"type": ["string", "null"]}}),
            "(string | null)[]",
        ),
        (
            json!({"anyOf": [{"$ref": "#/components/schemas/Ram"}, {"type": "null"}]}),
            "Ram | null",
        ),
        (
            json!({"oneOf": [{"type": "string", "const": "a"}, {"type": "string", "const": "b"}]}),
            "\"a\" | \"b\"",
        ),
        (
            json!({"type": "object", "additionalProperties": true}),
            "Record<string, unknown>",
        ),
        (json!(true), "unknown"),
        (json!({"$ref": "/admin/schema"}), "Record<string, unknown>"),
        (
            json!({"anyOf": [{"$ref": "/admin/schema"}, {"type": "null"}]}),
            "Record<string, unknown> | null",
        ),
        (
            json!({"type": "object", "properties": {"a": {"type": "boolean"}}, "required": ["a"]}),
            "{ a: boolean; }",
        ),
    ];
    for (schema, expected) in cases {
        assert_eq!(type_of(&schema, "test").unwrap(), expected, "{schema}");
    }
}

#[test]
fn an_unknown_shape_stops_the_generator() {
    for schema in [
        json!({"type": "string", "pattern": "x"}),
        json!({"allOf": []}),
        json!({"$ref": "#/elsewhere/Row"}),
        json!(false),
    ] {
        assert!(type_of(&schema, "test").is_err(), "{schema}");
    }
}

#[test]
fn a_document_gives_interfaces_answers_bodies_and_paths() {
    let document = json!({
        "paths": {
            "/b/{id}": {"delete": {"operationId": "drop_b", "responses": {"200": {
                "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Gone"}}}
            }}}},
            "/a": {
                "post": {"operationId": "make_a",
                    "requestBody": {"content": {"application/json": {"schema": {"type": "object", "additionalProperties": true}}}},
                    "responses": {"202": {}}},
                "get": {"operationId": "list_a", "responses": {"200": {
                    "content": {"application/json": {"schema": {"type": "array", "items": {"type": "string"}}}}
                }}},
            },
        },
        "components": {"schemas": {"Gone": {
            "type": "object",
            "description": "What went.",
            "properties": {"z": {"type": "string"}, "id": {"type": "integer"}, "b": {"type": "boolean"}},
            "required": ["z", "id"],
        }}},
    });
    let files = generate(&document).unwrap();
    assert_eq!(files[0].0, "api.ts");
    assert_eq!(
        files[0].1,
        format!(
            "{HEADER}// The Gateway's answers and request bodies (E-2.1), as TypeScript types;\n// each operation's answer and body are in operations.ts, exported from here too.\n\n/** What went. */\nexport interface Gone {{\n  z: string;\n  id: number;\n  b?: boolean;\n}}\n\nexport * from \"./operations.ts\";\n"
        )
    );
    // The operations' types, split from api.ts for the 500-line limit,
    // import only the shapes they name.
    assert_eq!(files[1].0, "operations.ts");
    assert_eq!(
        files[1].1,
        format!(
            "{HEADER}// Each operation's answer when it works, and its request body (E-2.1).\n\nimport type {{ Gone }} from \"./api.ts\";\n\nexport type ListAAnswer = string[];\nexport type MakeABody = Record<string, unknown>;\nexport type DropBAnswer = Gone;\n"
        )
    );
    assert_eq!(files[2].0, "routes.ts");
    assert!(
        files[2].1.contains(
            "  GET:\n    | \"/a\";\n  POST:\n    | \"/a\";\n  DELETE:\n    | `/b/${string}`;\n"
        ),
        "{}",
        files[2].1
    );
}
