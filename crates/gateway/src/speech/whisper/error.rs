//! Failures to open or call whisper.cpp.

use std::ffi::{NulError, c_int};
use std::io;
use std::path::PathBuf;

/// A failure to open or call whisper.cpp b4938.
#[derive(Debug, thiserror::Error)]
pub(crate) enum WhisperError {
    /// The library could not be opened.
    #[error("open whisper library {}", path.display())]
    OpenLibrary {
        /// The library's path.
        path: PathBuf,
        /// The system's refusal.
        #[source]
        source: io::Error,
    },
    /// The library lacks a function the binding needs.
    #[error("load whisper symbol {symbol}")]
    LoadSymbol {
        /// The missing function's name.
        symbol: &'static str,
        /// The system's refusal.
        #[source]
        source: io::Error,
    },
    /// A path whisper's narrow C text cannot carry.
    #[error("whisper model path is not valid UTF-8: {}", path.display())]
    NonUtf8ModelPath {
        /// The path.
        path: PathBuf,
    },
    /// Text for whisper holds a null byte.
    #[error("{value} contains an interior null byte")]
    InteriorNull {
        /// What the text was.
        value: &'static str,
        /// Where the null byte is.
        #[source]
        source: NulError,
    },
    /// whisper refused a speech model.
    #[error("whisper rejected model {}", path.display())]
    NullContext {
        /// The model's path.
        path: PathBuf,
    },
    /// whisper could not make a decoding state.
    #[error("whisper could not create a decoding state")]
    NullState,
    /// A count beyond C's `int`.
    #[error("{value} count exceeds the whisper C API limit")]
    CountOverflow {
        /// What was counted.
        value: &'static str,
    },
    /// The token list was too short for whisper's answer.
    #[error("whisper token buffer needs {required} entries")]
    TokenBufferTooSmall {
        /// The entries whisper needs.
        required: usize,
    },
    /// whisper could not split text into tokens.
    #[error("whisper tokenization failed with code {code}")]
    Tokenize {
        /// whisper's answer.
        code: c_int,
    },
    /// A decoding pass failed or was stopped.
    #[error("whisper inference failed with code {code}")]
    Inference {
        /// whisper's answer.
        code: c_int,
    },
    /// whisper gave no text for a segment.
    #[error("whisper returned no text for segment {segment}")]
    NullSegmentText {
        /// The segment.
        segment: c_int,
    },
    /// whisper gave no text for a token.
    #[error("whisper returned no text for token {token} in segment {segment}")]
    NullTokenText {
        /// The segment.
        segment: c_int,
        /// The token.
        token: c_int,
    },
    /// A segment the last pass does not have.
    #[error("whisper segment {segment} is outside 0..{count}")]
    InvalidSegment {
        /// The segment asked for.
        segment: c_int,
        /// The segments there are.
        count: c_int,
    },
    /// A token its segment does not have.
    #[error("whisper token {token} is outside 0..{count} in segment {segment}")]
    InvalidToken {
        /// The segment.
        segment: c_int,
        /// The token asked for.
        token: c_int,
        /// The tokens the segment has.
        count: c_int,
    },
    /// whisper gave no system line.
    #[error("whisper returned no system information")]
    NullSystemInfo,
    /// whisper refused the voice-activity model.
    #[error("whisper rejected VAD model {}", path.display())]
    NullVadContext {
        /// The model's path.
        path: PathBuf,
    },
    /// whisper could not run the voice-activity detector.
    #[error("whisper speech detection failed")]
    VadDetect,
    /// whisper gave other than one probability for one chunk.
    #[error("whisper reported {actual} speech probabilities for one window")]
    VadProbabilityCount {
        /// The probabilities whisper reported.
        actual: c_int,
    },
    /// A chunk for the detector was not one 512-sample window.
    #[error("a speech-detection chunk needs 512 samples, got {samples}")]
    VadChunkLength {
        /// The samples given.
        samples: usize,
    },
}
