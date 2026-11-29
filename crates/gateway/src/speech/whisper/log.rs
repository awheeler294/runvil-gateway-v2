//! whisper's and ggml's log lines into the Gateway's log.

use std::borrow::Cow;
use std::ffi::{CStr, c_char, c_int, c_void};

/// The log target of whisper's lines.
const TARGET: &str = "whisper_cpp";

/// b4938's `ggml_log_callback`, installed for the whole process by
/// `WhisperLibrary::set_log_callback`. Never panics (unwinding across C
/// ends the process): no locks, no indexing, no unwrap.
extern "C" fn tracing_bridge(level: c_int, text: *const c_char, _user_data: *mut c_void) {
    if text.is_null() {
        return;
    }
    // SAFETY: ggml_log_callback passes a valid null-terminated string for
    // the length of the call; null returned above.
    let bytes = unsafe { CStr::from_ptr(text) }.to_bytes();
    let message = render_text(bytes);
    // The macros need a fixed level per call site, so the level picks one.
    let level = bridged_level(level, &message);
    if level == tracing::Level::ERROR {
        tracing::error!(target: TARGET, "{message}");
    } else if level == tracing::Level::WARN {
        tracing::warn!(target: TARGET, "{message}");
    } else if level == tracing::Level::INFO {
        tracing::info!(target: TARGET, "{message}");
    } else if level == tracing::Level::DEBUG {
        tracing::debug!(target: TARGET, "{message}");
    } else {
        tracing::trace!(target: TARGET, "{message}");
    }
}

/// The bridge, as `whisper_log_set` takes it.
pub(crate) const TRACING_BRIDGE: super::raw::LogCallback = Some(tracing_bridge);

/// How the INFO lines `whisper_vad_detect_speech_no_reset` writes on every
/// call begin in b4938 (about 31 calls a second while listening); its
/// failure lines begin with the same name and keep their level.
const VAD_PER_CALL_LINES: [&str; 4] = [
    "whisper_vad_detect_speech_no_reset: detecting speech in ",
    "whisper_vad_detect_speech_no_reset: n_chunks: ",
    "whisper_vad_detect_speech_no_reset: props size: ",
    "whisper_vad_detect_speech_no_reset: vad time = ",
];

/// A line's log level: the detector's lines on every chunk drop to trace;
/// every other line keeps its own.
fn bridged_level(level: c_int, message: &str) -> tracing::Level {
    if VAD_PER_CALL_LINES
        .iter()
        .any(|line| message.starts_with(line))
    {
        tracing::Level::TRACE
    } else {
        tracing_level(level)
    }
}

/// b4938's `enum ggml_log_level` as a log level. Continuation pieces,
/// "none" and unknown values go to debug, so they cannot flood the log.
fn tracing_level(level: c_int) -> tracing::Level {
    const GGML_LOG_LEVEL_INFO: c_int = 2;
    const GGML_LOG_LEVEL_WARN: c_int = 3;
    const GGML_LOG_LEVEL_ERROR: c_int = 4;
    match level {
        GGML_LOG_LEVEL_ERROR => tracing::Level::ERROR,
        GGML_LOG_LEVEL_WARN => tracing::Level::WARN,
        GGML_LOG_LEVEL_INFO => tracing::Level::INFO,
        _ => tracing::Level::DEBUG,
    }
}

/// One line as text, bad bytes replaced and whisper's line end removed.
fn render_text(bytes: &[u8]) -> Cow<'_, str> {
    match String::from_utf8_lossy(bytes) {
        Cow::Borrowed(text) => Cow::Borrowed(text.trim_end_matches(['\r', '\n'])),
        Cow::Owned(mut text) => {
            let kept = text.trim_end_matches(['\r', '\n']).len();
            text.truncate(kept);
            Cow::Owned(text)
        }
    }
}

#[cfg(test)]
#[path = "log-tests.rs"]
pub(super) mod tests;
