//! A small TypeScript token scanner for the page's checks (`web-check`) and
//! the ID check's reading of browser-test titles.
//!
//! It keeps words (identifiers, keywords and numbers), plain string
//! literals with their text, and punctuation; it drops comments and regular
//! expression literals, and gives a template literal with `${…}` in it as
//! [`TsToken::Template`]. So a word inside a comment or a string never
//! counts as code.

/// One token of TypeScript source, with its 1-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TsToken {
    /// An identifier, keyword or number.
    Word(String, usize),
    /// A `'…'`, `"…"` or `` `…` `` literal without substitutions: its text.
    Str(String, usize),
    /// A template literal with substitutions.
    Template(usize),
    /// One punctuation character.
    Punct(char, usize),
}

impl TsToken {
    /// Whether this is the word `word`.
    pub(crate) fn is_word(&self, word: &str) -> bool {
        matches!(self, Self::Word(text, _) if text == word)
    }

    /// Whether this is the punctuation `c`.
    pub(crate) fn is_punct(&self, c: char) -> bool {
        matches!(self, Self::Punct(p, _) if *p == c)
    }

    /// The text of a plain string literal.
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Str(text, _) => Some(text),
            _ => None,
        }
    }

    /// Its line.
    pub(crate) fn line(&self) -> usize {
        match self {
            Self::Word(_, line)
            | Self::Str(_, line)
            | Self::Template(line)
            | Self::Punct(_, line) => *line,
        }
    }
}

/// Words after which a `/` starts a regular expression, not a division.
const BEFORE_REGEX: &[&str] = &[
    "return",
    "typeof",
    "case",
    "do",
    "else",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "instanceof",
    "yield",
    "await",
];

struct Scanner {
    chars: Vec<char>,
    at: usize,
    line: usize,
    tokens: Vec<TsToken>,
}

impl Scanner {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    /// Moves past one character, counting lines.
    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.at).copied()?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    /// Whether a `/` here starts a regular expression.
    fn regex_allowed(&self) -> bool {
        match self.tokens.last() {
            None => true,
            Some(TsToken::Str(..) | TsToken::Template(_)) => false,
            Some(TsToken::Punct(c, _)) => !matches!(c, ')' | ']' | '}'),
            Some(TsToken::Word(word, _)) => BEFORE_REGEX.contains(&word.as_str()),
        }
    }

    fn skip_line_comment(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == '\n' {
                return;
            }
            self.bump();
        }
    }

    fn skip_block_comment(&mut self) {
        self.at += 2;
        while let Some(c) = self.bump() {
            if c == '*' && self.peek(0) == Some('/') {
                self.at += 1;
                return;
            }
        }
    }

    fn skip_regex(&mut self) {
        self.at += 1;
        let mut in_class = false;
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    self.bump();
                }
                '[' => in_class = true,
                ']' => in_class = false,
                '/' if !in_class => break,
                '\n' => return,
                _ => {}
            }
        }
        while self.peek(0).is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.at += 1;
        }
    }

    /// A `'…'` or `"…"` literal; escapes keep the escaped character.
    fn string(&mut self, quote: char) {
        let line = self.line;
        self.at += 1;
        let mut text = String::new();
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    if let Some(escaped) = self.bump() {
                        text.push(escaped);
                    }
                }
                c if c == quote => break,
                '\n' => break,
                c => text.push(c),
            }
        }
        self.tokens.push(TsToken::Str(text, line));
    }

    /// A `` `…` `` literal; with `${…}` it is a [`TsToken::Template`].
    fn template(&mut self) {
        let line = self.line;
        self.at += 1;
        let mut text = String::new();
        let mut substituted = false;
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    if let Some(escaped) = self.bump() {
                        text.push(escaped);
                    }
                }
                '`' => break,
                '$' if self.peek(0) == Some('{') => {
                    substituted = true;
                    self.at += 1;
                    let mut depth = 1usize;
                    while let Some(inner) = self.bump() {
                        match inner {
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                c => text.push(c),
            }
        }
        self.tokens.push(if substituted {
            TsToken::Template(line)
        } else {
            TsToken::Str(text, line)
        });
    }

    fn word(&mut self) {
        let line = self.line;
        let start = self.at;
        while self
            .peek(0)
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
        {
            self.at += 1;
        }
        let text: String = self.chars[start..self.at].iter().collect();
        self.tokens.push(TsToken::Word(text, line));
    }

    fn run(mut self) -> Vec<TsToken> {
        while let Some(c) = self.peek(0) {
            match c {
                '/' if self.peek(1) == Some('/') => self.skip_line_comment(),
                '/' if self.peek(1) == Some('*') => self.skip_block_comment(),
                '/' if self.regex_allowed() => self.skip_regex(),
                '\'' | '"' => self.string(c),
                '`' => self.template(),
                c if c.is_alphanumeric() || c == '_' || c == '$' => self.word(),
                c if c.is_whitespace() => {
                    self.bump();
                }
                c => {
                    self.tokens.push(TsToken::Punct(c, self.line));
                    self.at += 1;
                }
            }
        }
        self.tokens
    }
}

/// The tokens of `source`.
pub(crate) fn ts_tokens(source: &str) -> Vec<TsToken> {
    Scanner {
        chars: source.chars().collect(),
        at: 0,
        line: 1,
        tokens: Vec::new(),
    }
    .run()
}

/// Every module a file imports, with its line: `import … from "x"`,
/// `export … from "x"`, `import "x"`, `import("x")` and `require("x")`.
pub(crate) fn imports(tokens: &[TsToken]) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let next = tokens.get(at + 1);
        let after = tokens.get(at + 2);
        let named = if token.is_word("from") || token.is_word("import") {
            next.and_then(TsToken::text)
        } else {
            None
        };
        let called = if (token.is_word("import") || token.is_word("require"))
            && next.is_some_and(|t| t.is_punct('('))
        {
            after.and_then(TsToken::text)
        } else {
            None
        };
        if let Some(module) = named.or(called) {
            found.push((module.to_owned(), token.line()));
        }
    }
    found
}

/// The calls of the function `name` in a file: for each, its line and the
/// index of the token just after `name`'s opening `(`. A declaration
/// (`function name(`) and a mention in an import list are not calls.
pub(crate) fn calls(tokens: &[TsToken], name: &str) -> Vec<(usize, usize)> {
    tokens
        .iter()
        .enumerate()
        .filter(|(at, token)| {
            token.is_word(name)
                && tokens.get(at + 1).is_some_and(|t| t.is_punct('('))
                && !at
                    .checked_sub(1)
                    .and_then(|before| tokens.get(before))
                    .is_some_and(|t| t.is_word("function"))
        })
        .map(|(at, token)| (token.line(), at + 2))
        .collect()
}

/// The lines where `name` is given another name in an import or export
/// list (`import { name as other }`), which would hide its calls from
/// [`calls`].
pub(crate) fn renamed(tokens: &[TsToken], name: &str) -> Vec<usize> {
    tokens
        .windows(2)
        .filter(|pair| pair[0].is_word(name) && pair[1].is_word("as"))
        .map(|pair| pair[0].line())
        .collect()
}

/// In the call whose arguments start at `start`, the string given to the
/// property `property` of its first object argument (`{ hash: "#/local" }`),
/// if it is a plain string literal.
pub(crate) fn property_text(tokens: &[TsToken], start: usize, property: &str) -> Option<String> {
    let mut depth = 0usize;
    let mut braces = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(start) {
        match token {
            TsToken::Punct('(' | '[', _) => depth += 1,
            TsToken::Punct(')' | ']', _) => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            TsToken::Punct('{', _) => braces += 1,
            TsToken::Punct('}', _) => braces = braces.saturating_sub(1),
            TsToken::Word(word, _)
                if depth == 0
                    && braces == 1
                    && word == property
                    && tokens.get(at + 1).is_some_and(|t| t.is_punct(':')) =>
            {
                return tokens
                    .get(at + 2)
                    .and_then(TsToken::text)
                    .map(str::to_owned);
            }
            _ => {}
        }
    }
    None
}

/// The test titles in a Playwright spec file, with their lines:
/// `test("title", …)` and `test.only`, `.skip`, `.fixme`, `.fail` or
/// `.slow` with a title. `test.describe(…)` and `test.fail()` are not tests.
pub(crate) fn test_titles(tokens: &[TsToken]) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        if !token.is_word("test") {
            continue;
        }
        let before = at.checked_sub(1).and_then(|index| tokens.get(index));
        if before.is_some_and(|t| t.is_punct('.') || t.is_word("function")) {
            continue;
        }
        let mut next = at + 1;
        if tokens.get(next).is_some_and(|t| t.is_punct('.')) {
            let modifier = tokens.get(next + 1);
            let known = ["only", "skip", "fixme", "fail", "slow"];
            if !known
                .iter()
                .any(|word| modifier.is_some_and(|t| t.is_word(word)))
            {
                continue;
            }
            next += 2;
        }
        if tokens.get(next).is_some_and(|t| t.is_punct('('))
            && let Some(title) = tokens.get(next + 1).and_then(TsToken::text)
        {
            found.push((title.to_owned(), token.line()));
        }
    }
    found
}

#[cfg(test)]
#[path = "ts-tests.rs"]
mod tests;
