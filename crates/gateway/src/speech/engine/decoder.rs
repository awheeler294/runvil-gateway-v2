//! What a decoder is given and gives back, and how decoders are made.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::TranscribeError;

/// Which worker, and which decoding settings, a pass uses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DecodeMode {
    /// The quick interim pass.
    Interim,
    /// The accurate final pass.
    Final,
}

/// One whole pass, carrying everything it needs (workers keep nothing
/// between passes).
#[derive(Clone, Debug)]
pub(crate) struct DecodeRequest {
    mode: DecodeMode,
    samples: RequestSamples,
    guidance: Vec<String>,
    finalized: String,
    lifetime_guard: Option<RequestLifetime>,
    cancellation: Option<Arc<AtomicBool>>,
}

#[derive(Clone)]
struct RequestLifetime(Arc<dyn Send + Sync>);

impl fmt::Debug for RequestLifetime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RequestLifetime")
    }
}

/// The audio, handed back through `retirement` when the request ends.
struct RequestSamples {
    values: Vec<f32>,
    retirement: Option<Box<dyn FnOnce(Vec<f32>) + Send + 'static>>,
}

impl Clone for RequestSamples {
    /// A copy never hands the audio back.
    fn clone(&self) -> Self {
        Self {
            values: self.values.clone(),
            retirement: None,
        }
    }
}

impl fmt::Debug for RequestSamples {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestSamples")
            .field("values", &self.values.len())
            .field("retirement", &self.retirement.is_some())
            .finish()
    }
}

impl Drop for RequestSamples {
    fn drop(&mut self) {
        if let Some(retire) = self.retirement.take() {
            retire(std::mem::take(&mut self.values));
        }
    }
}

impl DecodeRequest {
    /// A pass over mono 16 kHz `samples`, guided by `guidance` (the
    /// vocabulary) and `finalized` (the text so far).
    pub(crate) fn new(
        mode: DecodeMode,
        samples: Vec<f32>,
        guidance: Vec<String>,
        finalized: String,
    ) -> Self {
        Self {
            mode,
            samples: RequestSamples {
                values: samples,
                retirement: None,
            },
            guidance,
            finalized,
            lifetime_guard: None,
            cancellation: None,
        }
    }

    /// Keeps `guard` alive until the worker is done with this request.
    pub(crate) fn with_lifetime_guard(mut self, guard: impl Send + Sync + 'static) -> Self {
        self.lifetime_guard = Some(RequestLifetime(Arc::new(guard)));
        self
    }

    /// The caller's cancel flag: it reads true once the caller no longer
    /// wants the pass, and the decoder may then stop early and fail. Copies
    /// share it.
    pub(crate) fn with_cancellation(mut self, flag: Arc<AtomicBool>) -> Self {
        self.cancellation = Some(flag);
        self
    }

    /// Hands the audio to `retire` when the request ends (copies never do).
    pub(crate) fn with_sample_retirement(
        mut self,
        retire: impl FnOnce(Vec<f32>) + Send + 'static,
    ) -> Self {
        self.samples.retirement = Some(Box::new(retire));
        self
    }

    /// Which pass this is.
    pub(crate) fn mode(&self) -> DecodeMode {
        self.mode
    }

    /// The mono 16 kHz audio.
    pub(crate) fn samples(&self) -> &[f32] {
        &self.samples.values
    }

    /// The vocabulary guiding the pass.
    pub(crate) fn guidance(&self) -> &[String] {
        &self.guidance
    }

    /// The text finalized so far.
    pub(crate) fn finalized(&self) -> &str {
        &self.finalized
    }

    /// The caller's cancel flag, if any.
    pub(crate) fn cancellation(&self) -> Option<&Arc<AtomicBool>> {
        self.cancellation.as_ref()
    }

    pub(crate) fn take_lifetime_guard(&mut self) -> Option<Arc<dyn Send + Sync>> {
        self.lifetime_guard.take().map(|guard| guard.0)
    }
}

/// A pass's text and, when its role asked, where each word ends.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct DecodeOutput {
    text: String,
    word_ends: Vec<u64>,
}

impl DecodeOutput {
    /// A text without word ends.
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            word_ends: Vec::new(),
        }
    }

    /// `text` with `word_ends`, kept only when there is exactly one end per
    /// word (split at white space).
    pub(crate) fn with_word_ends(text: impl Into<String>, mut word_ends: Vec<u64>) -> Self {
        let text = text.into();
        if word_ends.len() != text.split_whitespace().count() {
            word_ends.clear();
        }
        Self { text, word_ends }
    }

    /// The text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Where each word ends, in samples from the request's first; empty
    /// without word times.
    pub(crate) fn word_ends(&self) -> &[u64] {
        &self.word_ends
    }

    /// The text, without the word ends.
    pub(crate) fn into_text(self) -> String {
        self.text
    }
}

/// One decoder, kept on its worker's thread. It keeps nothing of a request
/// after answering it.
pub(crate) trait Decoder {
    /// Decodes one pass.
    ///
    /// # Errors
    /// The back end's failure, as a [`TranscribeError`].
    fn decode(&mut self, request: DecodeRequest) -> Result<DecodeOutput, TranscribeError>;
}

/// Makes each worker's decoder on that worker's own thread.
pub(crate) trait ModelFactory: fmt::Debug + Send + Sync + 'static {
    /// The decoder for `mode`; `None` only for a final worker with no
    /// final model.
    ///
    /// # Errors
    /// The back end's failure to load, as a [`TranscribeError`].
    fn create(&self, mode: DecodeMode) -> Result<Option<Box<dyn Decoder>>, TranscribeError>;
}
