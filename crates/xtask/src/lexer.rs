//! A small Rust token scanner for the checks.
//!
//! It keeps identifiers and punctuation and drops comments, string, byte and
//! character literals, numbers and lifetimes, so a word inside a comment or a
//! string (`"unsafe"`) never counts as code. [`scan`] also gives the text
//! of the string literals.

/// One token of Rust source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// An identifier or keyword, with its 1-based line.
    Ident(String, usize),
    /// One punctuation character.
    Punct(char),
}

impl Token {
    /// Whether this token is the identifier `word`.
    pub(crate) fn is_ident(&self, word: &str) -> bool {
        matches!(self, Self::Ident(text, _) if text == word)
    }

    /// Whether this token is the punctuation `c`.
    pub(crate) fn is_punct(&self, c: char) -> bool {
        matches!(self, Self::Punct(p) if *p == c)
    }
}

/// A plain or raw string literal of Rust source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Literal {
    /// Its text, escapes left as written.
    pub(crate) text: String,
    /// Its 1-based line.
    pub(crate) line: usize,
    /// How many tokens come before it.
    pub(crate) tokens_before: usize,
}

struct Scanner {
    chars: Vec<char>,
    at: usize,
    line: usize,
    /// The plain and raw string literals met so far.
    strings: Vec<Literal>,
}

impl Scanner {
    /// Skips the plain or raw string literal next with `skip`, keeping its
    /// text: what lies between its first and its last `"`.
    fn keep_string(&mut self, skip: fn(&mut Self), tokens_before: usize) {
        let (start, line) = (self.at, self.line);
        skip(self);
        let end = self.at.min(self.chars.len());
        let text: String = self.chars[start..end].iter().collect();
        let inner = text
            .find('"')
            .zip(text.rfind('"'))
            .filter(|(open, close)| open < close)
            .map_or("", |(open, close)| &text[open + 1..close]);
        self.strings.push(Literal {
            text: inner.to_owned(),
            line,
            tokens_before,
        });
    }

    fn skip_string(&mut self) {
        self.skip_quoted('"');
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn skip_line(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == '\n' {
                break;
            }
            self.bump();
        }
    }

    fn skip_block_comment(&mut self) {
        self.at += 2;
        let mut depth = 1;
        while depth > 0 {
            match (self.peek(0), self.peek(1)) {
                (Some('/'), Some('*')) => {
                    self.at += 2;
                    depth += 1;
                }
                (Some('*'), Some('/')) => {
                    self.at += 2;
                    depth -= 1;
                }
                (Some(_), _) => {
                    self.bump();
                }
                (None, _) => break,
            }
        }
    }

    /// Skips a quoted literal whose opening quote is next.
    fn skip_quoted(&mut self, quote: char) {
        self.bump();
        while let Some(c) = self.bump() {
            if c == '\\' {
                self.bump();
            } else if c == quote {
                break;
            }
        }
    }

    /// Skips a raw string whose `r` is next: `r"..."`, `r#"..."#`.
    fn skip_raw(&mut self) {
        self.bump();
        let mut hashes = 0;
        while self.peek(0) == Some('#') {
            self.bump();
            hashes += 1;
        }
        self.bump();
        while let Some(c) = self.bump() {
            if c == '"' && (0..hashes).all(|i| self.peek(i) == Some('#')) {
                self.at += hashes;
                break;
            }
        }
    }

    /// After `'`: a character literal, or a lifetime or label.
    fn skip_quote_or_lifetime(&mut self) {
        let is_char = matches!(
            (self.peek(1), self.peek(2)),
            (Some('\\'), _) | (Some(_), Some('\''))
        );
        if is_char {
            self.skip_quoted('\'');
        } else {
            self.bump();
            while self.peek(0).is_some_and(is_ident_char) {
                self.bump();
            }
        }
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek(0).filter(|c| is_ident_char(*c)) {
            word.push(c);
            self.bump();
        }
        word
    }
}

fn is_ident_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn is_raw_string_start(scanner: &Scanner, offset: usize) -> bool {
    if scanner.peek(offset) != Some('r') {
        return false;
    }
    let mut i = offset + 1;
    while scanner.peek(i) == Some('#') {
        i += 1;
    }
    scanner.peek(i) == Some('"')
}

/// Splits Rust source into tokens.
pub(crate) fn tokens(source: &str) -> Vec<Token> {
    scan(source).0
}

/// The tokens of Rust source, and the text of every plain (`"…"`) and raw
/// (`r#"…"#`) string literal in it, escapes left as written; byte and C
/// strings are left out.
pub(crate) fn scan(source: &str) -> (Vec<Token>, Vec<Literal>) {
    let mut scanner = Scanner {
        chars: source.chars().collect(),
        at: 0,
        line: 1,
        strings: Vec::new(),
    };
    let mut out = Vec::new();
    while let Some(c) = scanner.peek(0) {
        let next = scanner.peek(1);
        if c.is_whitespace() {
            scanner.bump();
        } else if c == '/' && next == Some('/') {
            scanner.skip_line();
        } else if c == '/' && next == Some('*') {
            scanner.skip_block_comment();
        } else if c == '"' {
            scanner.keep_string(Scanner::skip_string, out.len());
        } else if c == '\'' {
            scanner.skip_quote_or_lifetime();
        } else if is_raw_string_start(&scanner, 0) {
            scanner.keep_string(Scanner::skip_raw, out.len());
        } else if matches!(c, 'b' | 'c') && next == Some('"') {
            scanner.bump();
            scanner.skip_quoted('"');
        } else if c == 'b' && next == Some('\'') {
            scanner.bump();
            scanner.skip_quoted('\'');
        } else if matches!(c, 'b' | 'c') && is_raw_string_start(&scanner, 1) {
            scanner.bump();
            scanner.skip_raw();
        } else if c.is_ascii_digit() {
            scanner.word();
        } else if is_ident_char(c) {
            let line = scanner.line;
            let word = scanner.word();
            out.push(Token::Ident(word, line));
        } else {
            scanner.bump();
            out.push(Token::Punct(c));
        }
    }
    (out, scanner.strings)
}

#[cfg(test)]
#[path = "lexer-tests.rs"]
mod tests;
