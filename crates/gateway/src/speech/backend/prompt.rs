//! The prompt that steers whisper (S-23.2): the `[stt] vocabulary` (with
//! the client's prompt terms after it) as a glossary, cut to the speech
//! model's prompt room with a warning in the log, and for a final pass the
//! end of the text so far after it.

use crate::speech::whisper::WhisperContext;

/// The most characters a prompt may hold.
pub(crate) const MAX_PROMPT_CHARS: usize = 800;
/// The most tokens whisper takes as a prompt.
const MAX_PROMPT_TOKENS: usize = 224;
/// A final pass's room for the glossary: half, the text so far taking the
/// rest.
pub(crate) const GLOSSARY_TOKEN_BUDGET: usize = MAX_PROMPT_TOKENS / 2;

/// The last `max` bytes of `text`, starting at a character.
fn tail_chars(text: &str, max: usize) -> &str {
    let mut start = text.len().saturating_sub(max);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

/// `text` without null bytes.
fn without_nulls(text: &str) -> String {
    text.chars()
        .filter(|&character| character != '\0')
        .collect()
}

/// `prompt` without null bytes, keeping its last [`MAX_PROMPT_CHARS`].
pub(crate) fn sanitize_prompt(prompt: &str) -> String {
    tail_chars(&without_nulls(prompt), MAX_PROMPT_CHARS).to_owned()
}

/// `Glossary: a, b.` of the cleaned, non-empty terms; `None` without any.
fn glossary_prompt(vocabulary: &[String]) -> Option<String> {
    let terms: Vec<String> = vocabulary
        .iter()
        .map(|term| without_nulls(term.trim()))
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return None;
    }
    Some(format!("Glossary: {}.", terms.join(", ")))
}

/// How many tokens `context`'s model makes of `text`.
fn token_count(context: &WhisperContext, text: &str) -> usize {
    context
        .tokenize(text, text.len().max(1))
        .map_or(usize::MAX, |tokens| tokens.len())
}

/// The glossary of the leading terms of `vocabulary` that fit `budget`
/// tokens of `context`'s model. A cut is warned of only while `warned`
/// is false, which it then sets: once per role (S-23.2).
pub(crate) fn fit_glossary(
    context: &WhisperContext,
    vocabulary: &[String],
    budget: usize,
    warned: &mut bool,
) -> Option<String> {
    fit_glossary_counted(
        vocabulary,
        budget,
        |text| token_count(context, text),
        warned,
    )
}

/// [`fit_glossary`], counting tokens with `count`: the trailing terms go
/// first, with a warning (S-23.2).
fn fit_glossary_counted(
    vocabulary: &[String],
    budget: usize,
    count: impl Fn(&str) -> usize,
    warned: &mut bool,
) -> Option<String> {
    let mut len = vocabulary.len();
    let mut fitted = glossary_prompt(vocabulary)?;
    while fitted.len() > MAX_PROMPT_CHARS || count(&fitted) > budget {
        len -= 1;
        if len == 0 {
            if !std::mem::replace(warned, true) {
                tracing::warn!("no vocabulary term fits the speech model's prompt room");
            }
            return None;
        }
        fitted = glossary_prompt(&vocabulary[..len])?;
    }
    if len < vocabulary.len() && !std::mem::replace(warned, true) {
        tracing::warn!(
            kept = len,
            dropped = vocabulary.len() - len,
            "[stt] vocabulary cut to fit the speech model's prompt room"
        );
    }
    Some(fitted)
}

/// A final pass's prompt: `glossary`, then as much of the end of
/// `transcript` (the text so far) as fits, cut at a word.
pub(crate) fn final_prompt(
    context: &WhisperContext,
    glossary: Option<&str>,
    transcript: &str,
) -> String {
    final_prompt_counted(glossary, transcript, |text| token_count(context, text))
}

/// [`final_prompt`], counting tokens with `count`.
fn final_prompt_counted(
    glossary: Option<&str>,
    transcript: &str,
    count: impl Fn(&str) -> usize,
) -> String {
    let Some(glossary) = glossary else {
        return sanitize_prompt(transcript);
    };
    let cleaned = without_nulls(transcript);
    let char_budget = MAX_PROMPT_CHARS.saturating_sub(glossary.len() + 1);
    let mut tail = tail_chars(&cleaned, char_budget).trim_start();
    loop {
        if tail.is_empty() {
            return glossary.to_owned();
        }
        let combined = format!("{glossary} {tail}");
        if count(&combined) <= MAX_PROMPT_TOKENS {
            return combined;
        }
        tail = match tail.find(char::is_whitespace) {
            Some(index) => tail[index..].trim_start(),
            None => "",
        };
    }
}

/// An interim pass's prompt: the glossary alone, within the whole room;
/// `warned` as for [`fit_glossary`].
pub(crate) fn interim_prompt(
    context: &WhisperContext,
    vocabulary: &[String],
    warned: &mut bool,
) -> Option<String> {
    interim_prompt_counted(vocabulary, |text| token_count(context, text), warned)
}

/// [`interim_prompt`], counting tokens with `count`.
fn interim_prompt_counted(
    vocabulary: &[String],
    count: impl Fn(&str) -> usize,
    warned: &mut bool,
) -> Option<String> {
    fit_glossary_counted(vocabulary, MAX_PROMPT_TOKENS, count, warned)
}

#[cfg(test)]
#[path = "prompt-tests.rs"]
mod tests;
