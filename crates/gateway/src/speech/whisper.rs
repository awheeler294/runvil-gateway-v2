//! The binding to whisper.cpp, the speech runtime (S-23.4, S-23.5): it opens
//! the downloaded library ([`WhisperLibrary`]) and calls it safely: loading
//! a speech model ([`WhisperContext`]), one decoding pass over 16 kHz audio
//! ([`WhisperState`], [`FullParams`]), the Silero voice-activity detector
//! ([`VadContext`]), and whisper's own log lines into the Gateway's log.
//! Ported from Vinnie's `whisper-ffi` (spec R-95).
//!
//! This is the only place in `speech` with `unsafe`. Its rules:
//! - Raw whisper pointers live only behind the types that free them on drop
//!   (`ContextInner`, [`WhisperState`], [`VadContext`]); no raw pointer
//!   leaves the safe types, and none is freed or copied outside those drops.
//!   Each keeps the library loaded while it lives.
//! - The C layout is pinned to whisper.cpp b4938 on 64-bit systems: the
//!   structures' sizes, the symbols, and the offset of every member of
//!   `whisper_full_params` the binding writes (checked at compile time in
//!   `raw`). Moving to another whisper.cpp release updates the pin and those
//!   checks together; writing a member with no offset check first adds one.
//! - Every symbol is resolved when the library opens: a library without one
//!   is refused. The voice-activity symbols are
//!   `whisper_vad_default_context_params`,
//!   `whisper_vad_init_from_file_with_params`,
//!   `whisper_vad_detect_speech_no_reset`, `whisper_vad_reset_state`,
//!   `whisper_vad_n_probs`, `whisper_vad_probs` and `whisper_vad_free`;
//!   `whisper_vad_context_params` is 12 bytes, aligned to 4, with members at
//!   0, 4 and 8.
//! - The voice-activity detector never uses the graphics card: it computes
//!   on one processor thread, since detection runs on the processor anyway
//!   and asking for the card aborted CUDA builds
//!   (<https://github.com/ggml-org/whisper.cpp/issues/3508>). whisper reads a
//!   model file without checking it, so a file is checked against its
//!   SHA-256 pin before it is opened.
//! - The detector writes four INFO lines on every 32 ms chunk (it is only
//!   ever given whole chunks); the log bridge drops them to trace by their b4938
//!   text, so another release rechecks those lines.
//! - The callbacks handed to whisper (the log bridge, the abort check) never
//!   panic, since unwinding across C ends the process.
//! - Opening a library, loading a model and a decoding pass block their
//!   thread: they run on the speech workers (`speech::engine`), never on the
//!   Gateway's one runtime thread.

#![expect(
    unsafe_code,
    reason = "opening whisper.cpp at run time and calling its C functions needs unsafe"
)]

mod context;
mod error;
mod library;
mod log;
mod params;
mod raw;
mod vad;

pub(crate) use context::{WhisperContext, WhisperState};
pub(crate) use error::WhisperError;
pub(crate) use library::WhisperLibrary;
pub(crate) use params::FullParams;
pub(crate) use params::SamplingStrategy;
pub(crate) use vad::VadContext;

/// The log capture of the log bridge's tests, shared with the speech tests.
#[cfg(test)]
pub(crate) use log::tests::logged;

#[cfg(test)]
#[path = "whisper-tests.rs"]
mod tests;

/// The checks on the real runtime (the real suite only).
#[cfg(test)]
#[path = "whisper/real-tests.rs"]
mod real;
