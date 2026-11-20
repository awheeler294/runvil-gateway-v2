use super::{TsToken, calls, imports, property_text, test_titles, ts_tokens};

#[test]
fn comments_strings_and_regexes_hide_their_words() {
    let tokens = ts_tokens(
        "// import x from \"./a\";\n/* from \"./b\" */\nconst r = /from \"x\"/g;\nconst s = 'it\\'s';\nconst d = a / b / c;\n",
    );
    assert!(imports(&tokens).is_empty(), "{tokens:?}");
    assert!(tokens.contains(&TsToken::Str("it's".to_owned(), 4)));
    assert!(
        tokens.iter().any(|t| t.is_word("c")),
        "division kept its words"
    );
}

#[test]
fn templates_with_substitutions_are_not_plain_strings() {
    let tokens = ts_tokens("const a = `plain`;\nconst b = `x${ {y: 1}.y }z`;\nconst c = 1;");
    assert!(tokens.contains(&TsToken::Str("plain".to_owned(), 1)));
    assert!(tokens.contains(&TsToken::Template(2)));
    assert!(tokens.contains(&TsToken::Word("c".to_owned(), 3)));
}

#[test]
fn every_kind_of_import_is_found_with_its_line() {
    let source = "import { a } from \"./a.ts\";\nimport type { B } from './b.ts';\nimport \"./c.css\";\n\
                  export * from \"../d/index.ts\";\nconst e = await import(\"./e.ts\");\nconst f = require('./f');\n\
                  const g = Array.from(\"xyz\");\nconst h = { from: \"./h\" };\n";
    let found = imports(&ts_tokens(source));
    let expected: Vec<(String, usize)> = [
        ("./a.ts", 1),
        ("./b.ts", 2),
        ("./c.css", 3),
        ("../d/index.ts", 4),
        ("./e.ts", 5),
        ("./f", 6),
    ]
    .iter()
    .map(|(module, line)| ((*module).to_owned(), *line))
    .collect();
    assert_eq!(found, expected);
}

#[test]
fn calls_skip_declarations_and_import_lists() {
    let source = "import { registerScreen } from \"../../core/registry.ts\";\n\
                  export function registerScreen(screen: Screen): void {}\n\
                  registerScreen({ hash: \"#/local\", title: \"Local\" });\n\
                  core.registerScreen({ menu: { hash: \"#/no\" }, hash: `#/t${x}` });\n";
    let tokens = ts_tokens(source);
    let found = calls(&tokens, "registerScreen");
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, 3);
    assert_eq!(
        property_text(&tokens, found[0].1, "hash").as_deref(),
        Some("#/local")
    );
    assert_eq!(found[1].0, 4);
    assert_eq!(property_text(&tokens, found[1].1, "hash"), None);
}

#[test]
fn test_titles_are_read_from_playwright_specs() {
    let source = "test(\"s20_9_rows\", async () => {});\ntest.skip('c8_2_panel', () => {\n  test.fail();\n});\n\
                  test.describe(\"s1_1_group\", () => {});\nfunction test(x) {}\nother.test(\"s1_2_no\");\n\
                  test(`s20_10_details`, () => {});\n";
    let found = test_titles(&ts_tokens(source));
    let expected: Vec<(String, usize)> =
        [("s20_9_rows", 1), ("c8_2_panel", 2), ("s20_10_details", 8)]
            .iter()
            .map(|(title, line)| ((*title).to_owned(), *line))
            .collect();
    assert_eq!(found, expected);
}
