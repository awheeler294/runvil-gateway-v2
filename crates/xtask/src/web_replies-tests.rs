use super::reply_shapes;
use crate::fixture::Fixture;
use crate::web::ts_files;

/// What the check says about page files, as (path, text) pairs.
fn run(files: &[(&str, &str)]) -> Vec<String> {
    let fixture = Fixture::new("web-replies");
    for (path, text) in files {
        fixture.write(path, text);
    }
    let root = fixture.root();
    let all = ts_files(&root.join("web")).unwrap();
    reply_shapes(root, &all)
}

const TYPES: (&str, &str) = (
    "web/src/types/api.ts",
    "export interface Plain { name: string; }\nexport interface Bag { [key: string]: unknown; name: string; }\nexport type Free = Record<string, unknown>;\n",
);

#[test]
fn an_as_cast_to_a_written_out_shape_fails() {
    let found = run(&[(
        "web/src/services/a.ts",
        "const x = value as { name: string };\n",
    )]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("web/src/services/a.ts:1:"),
        "{found:?}"
    );
}

#[test]
fn a_local_type_with_snake_case_reply_fields_fails() {
    let text = "interface Row {\n  name: string;\n  size_bytes?: number;\n}\n";
    let found = run(&[("web/src/screens/x/a.ts", text)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("web/src/screens/x/a.ts:1:"),
        "{found:?}"
    );
    let alias = "export type Row = { started_by: string };\n";
    assert_eq!(run(&[("web/src/services/b.ts", alias)]).len(), 1);
}

#[test]
fn page_types_and_idiomatic_casts_pass() {
    let text = "export interface Row { readonly name: string; readonly sizeBytes: number; }\n\
                type Pair = { first: string; second: string };\n\
                type Keyed = { [key: string]: string };\n\
                const a = (value as Record<string, unknown>)[\"size_bytes\"];\n\
                const b = { size_bytes: 1 };\n\
                const c = \"as { x: 1 }\"; // value as { name: string }\n\
                function f(rows: { size_bytes: number }[]) { return rows; }\n";
    assert_eq!(
        run(&[("web/src/services/a.ts", text)]),
        Vec::<String>::new()
    );
}

#[test]
fn tests_the_types_folder_and_core_are_not_looked_at() {
    let bad = "const x = value as { name: string };\ninterface R { a_b: string }\n";
    for path in [
        "web/src/services/a.test.ts",
        "web/src/types/a.ts",
        "web/src/core/a.ts",
    ] {
        assert_eq!(run(&[(path, bad)]), Vec::<String>::new(), "{path}");
    }
}

#[test]
fn loose_of_a_type_with_an_index_signature_fails() {
    let own = "interface Bag { [key: string]: unknown }\nconst a = loose<Bag>(v);\nconst b: Loose<Bag> = a;\n";
    let found_own = run(&[("web/src/services/a.ts", own)]);
    assert_eq!(found_own.len(), 2, "{found_own:?}");
    let generated = "import type { Bag, Free, Plain } from \"../types/api.ts\";\n\
                     const a = loose<Bag>(v);\nconst b = loose<Free>(v);\nconst c = loose<Plain>(v);\n\
                     const d = loose<Record<string, string>>(v);\nconst e = loose<{ [k: string]: 1 }>(v);\n";
    let found_generated = run(&[TYPES, ("web/src/screens/x/a.ts", generated)]);
    assert_eq!(found_generated.len(), 4, "{found_generated:?}");
    assert!(found_generated[0].contains(":2:"), "{found_generated:?}");
}

#[test]
fn parts_are_looked_at_and_nothing_is_exempt() {
    let bad = "const x = value as { name: string };
const y = loose<Record<string, string>>(v);
";
    for path in [
        "web/src/parts/llama-cpp/read.ts",
        "web/src/services/sheet.ts",
        "web/src/screens/discover/search.ts",
    ] {
        assert_eq!(run(&[(path, bad)]).len(), 2, "{path}");
    }
}

#[test]
fn wrapped_casts_and_unions_and_quoted_snake_case_keys_fail() {
    let casts = "const a = v as Readonly<{ name: string }>;
const b = v as Array<{ name: string }>;
";
    assert_eq!(run(&[("web/src/services/a.ts", casts)]).len(), 2);
    let types = "type A = Readonly<{ size_bytes: number }>;
                 type B =
  | { kind: \"a\"; started_by: string }
  | { kind: \"b\" };
                 type C = { \"base_url\": string };
                 interface D { \"api_key\"?: string }
";
    let found = run(&[("web/src/screens/x/a.ts", types)]);
    assert_eq!(found.len(), 4, "{found:?}");
}

#[test]
fn wrapped_types_with_page_names_pass() {
    let text = "type A = Readonly<{ sizeBytes: number }>;
                type B = | { kind: \"a\"; startedBy: string } | { kind: \"b\" };
                type C = { \"content-type\": string; \"x-key\": string };
                type D = Readonly<Record<string, string>>;
                const a = v as Readonly<Row>;
const b = v as Array<string>;
                const c = { \"a_b\": 1 };
";
    assert_eq!(
        run(&[("web/src/services/a.ts", text)]),
        Vec::<String>::new()
    );
}
