//! What the template check reads before parsing, from minijinja's own
//! token stream (its lexer is linear and never recursive, and splits tags,
//! strings, comments, nested brackets and raw blocks exactly as its parser
//! does; the 13.3 re-review):
//!
//! - **Limits**, so a hostile template cannot exhaust the stack or the time
//!   S-11.20 allows: the parser goes one level deeper for each operator,
//!   filter, attribute or subscript chained in one expression and for each
//!   `elif`, and a very long chain is slow to parse. Refused: a tag with
//!   more than [`MAX_OPERATORS`] operators, filters, attributes and
//!   subscripts (each `+ - * / // ** % ~ | . = == != < <= > >=`, each
//!   opening `( [ {`, and each `not`, `and`, `or`, `if`, `else`, `is`,
//!   `in`), a tag with more than [`MAX_ARITHMETIC`] of the arithmetic ones
//!   (`+ - * / // ** % ~`, whose chains minijinja parses in a time that
//!   grows with the square of their length; KNOWN-PROBLEMS.md, 14.4's
//!   push), a tag with more than [`MAX_TOKENS`] tokens, and more than
//!   [`MAX_ELIFS`] `elif` branches open at once (the `elif`s of every
//!   `if` not yet closed, added together, so nested `if`s cannot
//!   multiply them; an `if` closed gives its back). All are set far above
//!   what real chat templates use; what they admit is parsed on a thread
//!   with a stack large enough for it ([`super::STACK`]).
//! - **The generation block** (S-11.20, step 1): each `{% generation %}`
//!   tag's word becomes `if true` and each `{% endgeneration %}`'s
//!   `endif`, every line kept.
//! - **Statements llama.cpp cannot run** (step 3): the first `with`,
//!   `autoescape`, `do`, `block`, `extends`, `include`, `import`, `from`
//!   or `raw` statement. A raw block reaches the token stream as text; it
//!   is known by the `{% raw %}` tag just before that text, which no token
//!   covers. Mentions in text, comments and strings are never statements.
//!
//! A lexer error stops the scan: the parse then stops at the same place
//! with its own message.

use minijinja::machinery::{Token, tokenize};
use minijinja::syntax::SyntaxConfig;

/// The most operators, filters, attributes and subscripts in one tag.
pub(crate) const MAX_OPERATORS: usize = 500;

/// The most arithmetic operators (`+ - * / // ** % ~`, unary `-` too) in
/// one tag: a template full of tags at this limit is checked in well under
/// a third of S-11.20's 3 seconds in a test build.
pub(crate) const MAX_ARITHMETIC: usize = 200;

/// The most tokens in one tag.
pub(crate) const MAX_TOKENS: usize = 4_000;

/// The most `elif` branches open at once.
pub(crate) const MAX_ELIFS: usize = 256;

/// The words counted as operators.
const KEYWORDS: [&str; 7] = ["not", "and", "or", "if", "else", "is", "in"];

/// The statements llama.cpp's engine cannot run (S-11.20, step 3).
const UNSUPPORTED: [&str; 9] = [
    "with",
    "autoescape",
    "do",
    "block",
    "extends",
    "include",
    "import",
    "from",
    "raw",
];

/// What the scan found.
pub(super) struct Scanned {
    /// The template with its generation blocks read as `if` blocks.
    pub(super) text: String,
    /// Step 3's problem, for after the parse.
    pub(super) unsupported: Option<String>,
}

/// A tag being read.
struct Tag<'a> {
    /// Its line.
    line: usize,
    /// Whether it is a statement (`{% %}`).
    statement: bool,
    /// Its tokens so far.
    tokens: usize,
    /// Its operators so far.
    operators: usize,
    /// Its arithmetic operators so far.
    arithmetic: usize,
    /// Its first token, when a word, with where it is.
    first: Option<(&'a str, usize, usize)>,
}

/// The line of each offset asked, in order (from 1).
struct Lines<'a> {
    /// The template.
    text: &'a str,
    /// The last offset asked.
    offset: usize,
    /// Its line.
    line: usize,
}

impl Lines<'_> {
    /// The line of `offset`.
    fn at(&mut self, offset: usize) -> usize {
        if offset < self.offset {
            self.offset = 0;
            self.line = 1;
        }
        let between = self.text.get(self.offset..offset).unwrap_or_default();
        self.line += between.matches('\n').count();
        self.offset = offset;
        self.line
    }
}

/// Whether `token` counts as an operator.
fn is_operator(token: &Token<'_>) -> bool {
    match token {
        Token::Ident(word) => KEYWORDS.contains(word),
        Token::Plus
        | Token::Minus
        | Token::Mul
        | Token::Div
        | Token::FloorDiv
        | Token::Pow
        | Token::Mod
        | Token::Dot
        | Token::Tilde
        | Token::Assign
        | Token::Pipe
        | Token::Eq
        | Token::Ne
        | Token::Gt
        | Token::Gte
        | Token::Lt
        | Token::Lte
        | Token::BracketOpen
        | Token::ParenOpen
        | Token::BraceOpen => true,
        _ => false,
    }
}

/// Whether `token` is an arithmetic operator.
fn is_arithmetic(token: &Token<'_>) -> bool {
    matches!(
        token,
        Token::Plus
            | Token::Minus
            | Token::Mul
            | Token::Div
            | Token::FloorDiv
            | Token::Pow
            | Token::Mod
            | Token::Tilde
    )
}

/// Step 3's problem with the statement `word` on `line`.
fn unsupported(word: &str, line: usize) -> String {
    format!(
        "Line {line}: '{word}' can't be used: llama-server's template engine doesn't support it (only set, if, for, macro, call, filter, break, continue, and generation)."
    )
}

/// Scans `template`: the first limit it breaks, or what was found.
pub(super) fn scan(template: &str) -> Result<Scanned, String> {
    let mut lines = Lines {
        text: template,
        offset: 0,
        line: 1,
    };
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    let mut found: Option<String> = None;
    let mut elifs = Elifs::default();
    let mut previous_end = 0_usize;
    let mut open: Option<Tag<'_>> = None;
    for item in tokenize(template, false, SyntaxConfig::default()) {
        let Ok((token, span)) = item else {
            break;
        };
        let (start, end) = (span.start_offset as usize, span.end_offset as usize);
        match token {
            Token::BlockStart | Token::VariableStart => {
                open = Some(Tag {
                    line: lines.at(start),
                    statement: matches!(token, Token::BlockStart),
                    tokens: 0,
                    operators: 0,
                    arithmetic: 0,
                    first: None,
                });
            }
            Token::BlockEnd | Token::VariableEnd => {
                if let Some(tag) = open.take() {
                    closed(&tag, &mut elifs, &mut edits, &mut found)?;
                }
            }
            Token::TemplateData(_) => {
                // Only a raw block's text follows a tag no token covers.
                let gap = template.get(previous_end..start).unwrap_or_default();
                if found.is_none() && gap.trim_end().ends_with("%}") {
                    let at = previous_end + gap.rfind("{%").unwrap_or_default();
                    found = Some(unsupported("raw", lines.at(at)));
                }
            }
            other => {
                if let Some(tag) = open.as_mut() {
                    read(tag, &other, start, end)?;
                }
            }
        }
        previous_end = end;
    }
    let mut text = String::with_capacity(template.len());
    let mut copied = 0;
    for (start, end, word) in edits {
        text.push_str(template.get(copied..start).unwrap_or_default());
        text.push_str(word);
        copied = end;
    }
    text.push_str(template.get(copied..).unwrap_or_default());
    Ok(Scanned {
        text,
        unsupported: found,
    })
}

/// Counts the token `token` (from `start` to `end`) of the tag `tag`.
fn read<'a>(tag: &mut Tag<'a>, token: &Token<'a>, start: usize, end: usize) -> Result<(), String> {
    tag.tokens += 1;
    if tag.tokens == 1
        && let Token::Ident(word) = token
    {
        tag.first = Some((word, start, end));
    }
    if is_operator(token) {
        tag.operators += 1;
    }
    if is_arithmetic(token) {
        tag.arithmetic += 1;
    }
    let line = tag.line;
    if tag.arithmetic > MAX_ARITHMETIC {
        return Err(format!(
            "Line {line}: syntax error: this tag is too complex to check (more than {MAX_ARITHMETIC} arithmetic operators: + - * / // ** % ~)"
        ));
    }
    if tag.operators > MAX_OPERATORS {
        return Err(format!(
            "Line {line}: syntax error: this tag is too complex to check (more than {MAX_OPERATORS} operators, filters, attributes and subscripts)"
        ));
    }
    if tag.tokens > MAX_TOKENS {
        return Err(format!(
            "Line {line}: syntax error: this tag is too long to check (more than {MAX_TOKENS} tokens)"
        ));
    }
    Ok(())
}

/// The `elif` branches of the `if`s not yet closed.
#[derive(Default)]
struct Elifs {
    /// Each open `if`'s, innermost last.
    open: Vec<usize>,
    /// All of them.
    total: usize,
}

/// What the closed statement `tag` means: an `if` opened or closed, an
/// `elif` counted, a generation tag read as an `if`, an unsupported
/// statement noted.
fn closed(
    tag: &Tag<'_>,
    elifs: &mut Elifs,
    edits: &mut Vec<(usize, usize, &'static str)>,
    found: &mut Option<String>,
) -> Result<(), String> {
    let (true, Some((word, start, end))) = (tag.statement, tag.first) else {
        return Ok(());
    };
    // A generation block is read as an `if` (step 1), so it opens and
    // closes like one here too (the 13.3 re-review).
    if word == "generation" && tag.tokens == 1 {
        edits.push((start, end, "if true"));
    }
    if word == "endgeneration" && tag.tokens == 1 {
        edits.push((start, end, "endif"));
    }
    match word {
        "if" | "generation" => elifs.open.push(0),
        "endif" | "endgeneration" => {
            let closed = elifs.open.pop().unwrap_or_default();
            elifs.total = elifs.total.saturating_sub(closed);
        }
        "elif" => {
            if let Some(branches) = elifs.open.last_mut() {
                *branches += 1;
                elifs.total += 1;
            }
            if elifs.total > MAX_ELIFS {
                return Err(format!(
                    "Line {}: syntax error: this template has more than {MAX_ELIFS} elif branches open at once",
                    tag.line
                ));
            }
        }
        word if found.is_none() && UNSUPPORTED.contains(&word) => {
            *found = Some(unsupported(word, tag.line));
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[path = "limits-templates.rs"]
mod templates;

#[cfg(test)]
#[path = "limits-tests.rs"]
mod tests;
