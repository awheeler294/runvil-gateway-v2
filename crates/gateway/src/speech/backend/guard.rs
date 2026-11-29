//! The guard against interim text whisper invents over silence and noise
//! (S-23.7: "so the model does not invent text").

/// A pass above this no-speech probability may have decoded silence.
const NO_SPEECH_THRESHOLD: f32 = 0.6;
/// A pass below this mean token log-probability is a low-confidence guess.
const LOG_PROBABILITY_THRESHOLD: f32 = -1.0;
/// Copies of one run of words in a row that mark a decoder loop; people
/// repeat a word or short phrase up to three times, as in "no no no".
const LOOP_COPIES: usize = 4;

/// What whisper reported about one interim pass's tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TokenStats {
    /// The highest no-speech probability of the pass's segments; `None`
    /// when whisper reported none.
    pub(crate) no_speech: Option<f32>,
    /// The mean natural log of the pass's token probabilities; `None` for a
    /// pass without tokens.
    pub(crate) mean_log_probability: Option<f32>,
}

impl TokenStats {
    /// The stats of a pass's segments, each given as its no-speech
    /// probability and its token probabilities: the highest no-speech
    /// probability, and the mean log-probability over every token.
    pub(crate) fn from_segments<T>(segments: impl IntoIterator<Item = (f32, T)>) -> Self
    where
        T: IntoIterator<Item = f32>,
    {
        let mut no_speech = None;
        let mut probabilities = Vec::new();
        for (segment_no_speech, tokens) in segments {
            no_speech = Some(no_speech.map_or(segment_no_speech, |highest: f32| {
                highest.max(segment_no_speech)
            }));
            probabilities.extend(tokens);
        }
        Self {
            no_speech,
            mean_log_probability: mean_log_probability(probabilities),
        }
    }

    /// Whether the pass is a low-confidence guess over likely silence.
    fn vetoes(self) -> bool {
        let Some(mean) = self.mean_log_probability else {
            return false;
        };
        mean < LOG_PROBABILITY_THRESHOLD
            && self
                .no_speech
                .is_none_or(|no_speech| no_speech > NO_SPEECH_THRESHOLD)
    }
}

/// The mean natural log of `probabilities`; `None` when there are none.
fn mean_log_probability(probabilities: impl IntoIterator<Item = f32>) -> Option<f32> {
    let (sum, count) = probabilities
        .into_iter()
        .fold((0.0_f32, 0.0_f32), |(sum, count), probability| {
            (sum + probability.ln(), count + 1.0)
        });
    (count > 0.0).then(|| sum / count)
}

/// `text` with its loops collapsed, or empty when `stats` mark it as
/// invented.
pub(crate) fn guard_interim(text: &str, stats: TokenStats) -> String {
    if stats.vetoes() {
        return String::new();
    }
    collapse_loops(text)
}

/// `text` with every run of at least [`LOOP_COPIES`] copies in a row of the
/// same words cut to one copy, ending with the run's last word so its
/// closing punctuation stays.
fn collapse_loops(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>();
    let keys = words
        .iter()
        .map(|word| normalized(word))
        .collect::<Vec<_>>();
    let mut kept = Vec::with_capacity(words.len());
    let mut index = 0;
    while index < words.len() {
        if let Some((width, copies)) = keys.get(index..).and_then(loop_at) {
            let end = index + width * copies;
            kept.extend(words.iter().skip(index).take(width - 1).copied());
            kept.extend(words.get(end - 1).copied());
            index = end;
        } else {
            kept.extend(words.get(index).copied());
            index += 1;
        }
    }
    if kept.len() == words.len() {
        text.to_owned()
    } else {
        kept.join(" ")
    }
}

/// The width and copy count of the narrowest run of words that starts
/// `keys` and repeats at least [`LOOP_COPIES`] times in a row.
fn loop_at(keys: &[String]) -> Option<(usize, usize)> {
    (1..=keys.len() / LOOP_COPIES).find_map(|width| {
        let (gram, rest) = keys.split_at(width);
        let copies = 1 + rest
            .chunks_exact(width)
            .take_while(|chunk| *chunk == gram)
            .count();
        (copies >= LOOP_COPIES).then_some((width, copies))
    })
}

/// `word` lowercased to its letters and digits.
fn normalized(word: &str) -> String {
    word.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
#[path = "guard-tests.rs"]
mod tests;
