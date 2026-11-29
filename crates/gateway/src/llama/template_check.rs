//! The chat template check (S-11.20): whether a chat template given as text
//! can be used, without running it.
//!
//! A blank template passes. Otherwise, in order:
//! 1. `{% generation %}` and `{% endgeneration %}` (with `-` or `+` marks)
//!    are read as a block: each becomes an `if` of its own, keeping every
//!    line where it was ([`limits`]).
//! 2. The template is parsed as Jinja, with loop controls and macros, by
//!    `minijinja` (parsing only; nothing is rendered). A parse error gives
//!    `Line <n>: syntax error: <the parser's description>`. A `break` or
//!    `continue` outside a loop is not caught (S-11.20): the template is
//!    then parsed once more inside a loop of its own, on the same lines.
//! 3. The first `with`, `autoescape`, `do`, `block`, `extends`, `include`,
//!    `import`, `from` or `raw` statement is refused: llama.cpp's own
//!    engine knows only nine statements. Mentions in text, comments and
//!    strings pass.
//!
//! Steps 1 and 3 and limits that keep a hostile template from overflowing
//! the stack or taking longer than S-11.20 allows are read from minijinja's
//! own token stream before the parse ([`limits`]), so they split the
//! template exactly as the parser does; the parse runs on a thread of its
//! own with a stack large enough for what the limits admit ([`STACK`]).
//!
//! The token stream comes from minijinja's `unstable_machinery` feature,
//! which is exempt from semver: any minijinja upgrade must pass these tests
//! (here and in [`limits`]) and get a fresh review.
//!
//! It is a plain function, quick enough for 20,000 tags of the largest
//! allowed size; callers with requests to answer run it on a blocking task
//! (S-11.21, [`at_load`]; S-11.22, [`routes`]).

pub(crate) mod at_load;
mod limits;
mod routes;

use minijinja::{Environment, Error};

/// The stack of the thread that parses (reserved, not taken, until used).
const STACK: usize = 64 << 20;

/// Whether the template `template` can be used; else `Line <n>: ...`.
pub(crate) fn check(template: &str) -> Result<(), String> {
    if template.trim().is_empty() {
        return Ok(());
    }
    let scanned = limits::scan(template)?;
    let text = scanned.text;
    std::thread::Builder::new()
        .name("chat-template-check".to_owned())
        .stack_size(STACK)
        .spawn(move || parsed(&text))
        .map_err(|error| format!("the template could not be checked ({error})"))?
        .join()
        .map_err(|_| "the template could not be checked".to_owned())??;
    scanned.unsupported.map_or(Ok(()), Err)
}

/// Step 2: parses `text` as Jinja.
fn parsed(text: &str) -> Result<(), String> {
    let first = Environment::new().template_from_str(text).map(drop);
    match first {
        Err(error) if outside_a_loop(&error) => {
            // On the same lines: the loop's own tags add none.
            let looped = format!("{{% for gateway_loop in [0] %}}{text}{{% endfor %}}");
            Environment::new()
                .template_from_str(&looped)
                .map(drop)
                .map_err(|error| said(&error))
        }
        other => other.map_err(|error| said(&error)),
    }
}

/// Whether `error` is only a `break` or `continue` outside a loop.
fn outside_a_loop(error: &Error) -> bool {
    error
        .detail()
        .is_some_and(|detail| detail.ends_with("must be placed inside a loop"))
}

/// `error` in S-11.20's words: `Line <n>: syntax error: <detail>`.
fn said(error: &Error) -> String {
    let line = error.line().unwrap_or(1);
    match error.detail() {
        Some(detail) => format!("Line {line}: {}: {detail}", error.kind()),
        None => format!("Line {line}: {}", error.kind()),
    }
}

#[cfg(test)]
#[path = "template_check-tests.rs"]
mod tests;
