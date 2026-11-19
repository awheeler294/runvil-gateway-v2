use super::{Token, scan, tokens};

fn idents(source: &str) -> Vec<String> {
    tokens(source)
        .into_iter()
        .filter_map(|token| match token {
            Token::Ident(word, _) => Some(word),
            Token::Punct(_) => None,
        })
        .collect()
}

#[test]
fn comments_and_literals_are_dropped() {
    let source = r##"
        // unsafe in a comment
        /* unsafe /* nested unsafe */ still comment */
        /// unsafe in a doc comment
        let a = "unsafe \" still string";
        let b = r#"unsafe "quoted" raw"#;
        let c = b"unsafe";
        let d = br"unsafe";
        let e = c"unsafe";
        let f = 'u';
        let g = '\'';
        let h = b'\\';
        kept
    "##;
    let words = idents(source);
    assert!(!words.contains(&"unsafe".to_owned()), "{words:?}");
    assert!(words.contains(&"kept".to_owned()), "{words:?}");
}

#[test]
fn lifetimes_are_not_char_literals() {
    let words = idents("fn f<'a>(x: &'a str) -> &'a str { x } unsafe");
    assert!(words.contains(&"unsafe".to_owned()), "{words:?}");
    assert!(!words.contains(&"a".to_owned()), "{words:?}");
}

#[test]
fn lines_are_counted_through_literals_and_comments() {
    let source = "/* one\n two */\n\"three\nfour\"\nword";
    let found = tokens(source);
    assert_eq!(found, vec![Token::Ident("word".to_owned(), 5)]);
}

#[test]
fn raw_identifiers_and_numbers() {
    let words = idents("let r#type = 1.5e3u32; x");
    assert_eq!(words, vec!["let", "r", "type", "x"]);
}

#[test]
fn plain_and_raw_strings_are_kept_with_their_lines_and_places() {
    let source = "let a = \"/health\";\n// \"/comment\"\nlet b = r#\"/raw \"x\"\"#;\nlet c = b\"/bytes\";\nlet d = \"a\\\"b\";\n";
    let kept: Vec<_> = scan(source)
        .1
        .into_iter()
        .map(|literal| (literal.text, literal.line, literal.tokens_before))
        .collect();
    assert_eq!(
        kept,
        [
            ("/health".to_owned(), 1, 3),
            ("/raw \"x\"".to_owned(), 3, 7),
            ("a\\\"b".to_owned(), 5, 15),
        ]
    );
}
