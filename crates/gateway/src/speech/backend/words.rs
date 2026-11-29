//! Where each word of an interim pass ends, from whisper's token times
//! (S-23.7: the take's agreement reads them).

use std::time::Duration;

use crate::speech::engine::EnginePolicy;
use crate::speech::whisper::{WhisperError, WhisperState};

const MICROS_PER_SECOND: u128 = 1_000_000;

/// Where each word of `state`'s latest pass ends, in samples from its first
/// sample and held within its `window` samples; empty when the pass timed
/// no tokens.
pub(crate) fn pass_word_ends(
    state: &WhisperState,
    window: usize,
) -> Result<Vec<u64>, WhisperError> {
    let mut tokens = Vec::new();
    for segment in 0..state.segment_count() {
        for token in 0..state.token_count(segment)? {
            let Some(span) = state.token_span(segment, token)? else {
                return Ok(Vec::new());
            };
            tokens.push((state.token_text(segment, token)?, span.end));
        }
    }
    let window = u64::try_from(window).unwrap_or(u64::MAX);
    Ok(word_ends(
        tokens.iter().map(|(text, end)| (text.as_str(), *end)),
        window,
    ))
}

/// The end of each word (split at white space) `tokens` spell, in samples
/// from the first sample and held at `window`. A word ends where the last
/// token adding a character to it ends; special tokens, which whisper
/// names `[_..._]`, spell nothing.
pub(crate) fn word_ends<'a>(
    tokens: impl IntoIterator<Item = (&'a str, Duration)>,
    window: u64,
) -> Vec<u64> {
    let mut ends = Vec::new();
    let mut in_word = false;
    for (text, end) in tokens {
        if text.starts_with("[_") && text.ends_with(']') {
            continue;
        }
        let end = samples(end).min(window);
        for character in text.chars() {
            if character.is_whitespace() {
                in_word = false;
            } else if in_word {
                if let Some(last) = ends.last_mut() {
                    *last = end;
                }
            } else {
                ends.push(end);
                in_word = true;
            }
        }
    }
    ends
}

/// `offset` in 16 kHz samples.
fn samples(offset: Duration) -> u64 {
    let rate = u128::try_from(EnginePolicy::SAMPLE_RATE).unwrap_or(u128::MAX);
    u64::try_from(offset.as_micros().saturating_mul(rate) / MICROS_PER_SECOND).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "words-tests.rs"]
mod tests;
