//! The Silero voice-activity detector inside whisper.cpp, chunk by chunk.

use std::ffi::{CString, c_int};
use std::fmt;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

use super::library::{LibraryInner, WhisperLibrary};
use super::{WhisperError, raw};

/// A loaded Silero model and its running state: each chunk carries on from
/// the last, so one detector follows one stream of audio.
pub(crate) struct VadContext {
    pointer: NonNull<raw::VadContext>,
    library: Arc<LibraryInner>,
}

impl fmt::Debug for VadContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VadContext")
            .field("pointer", &self.pointer)
            .finish_non_exhaustive()
    }
}

// SAFETY: the detector is a heap object on the processor with no tie to a
// thread, and every call goes through `&mut self` or Drop, so moving it
// hands it whole to the other thread. It is not Sync: whisper rewrites its
// graph, buffer and state on every call.
unsafe impl Send for VadContext {}

impl VadContext {
    /// Samples in one Silero chunk of 16 kHz audio (32 ms).
    pub(crate) const CHUNK_SAMPLES: usize = 512;

    /// Loads the Silero model at `model` on one processor thread, never the
    /// graphics card. whisper reads the file without checking it, so the
    /// caller checks its SHA-256 pin first. Blocks its thread.
    ///
    /// # Errors
    /// [`WhisperError::NonUtf8ModelPath`] or [`WhisperError::InteriorNull`]
    /// when the path cannot cross to C, [`WhisperError::NullVadContext`]
    /// when whisper refuses the file.
    pub(crate) fn new(library: &WhisperLibrary, model: &Path) -> Result<Self, WhisperError> {
        let Some(model_text) = model.to_str() else {
            return Err(WhisperError::NonUtf8ModelPath {
                path: model.to_path_buf(),
            });
        };
        let model_text = CString::new(model_text).map_err(|source| WhisperError::InteriorNull {
            value: "VAD model path",
            source,
        })?;
        let functions = &library.inner.functions;
        // SAFETY: the function matches b4938 and takes nothing.
        let mut native = unsafe { (functions.vad_default_context_params)() };
        // The detector runs on the processor anyway, and asking for the
        // card aborts CUDA builds (whisper.cpp issue 3508).
        native.use_gpu = false;
        native.n_threads = 1;
        // SAFETY: the function matches b4938, model_text is a live
        // null-terminated path, and native came from the same library.
        let pointer =
            unsafe { (functions.vad_init_from_file_with_params)(model_text.as_ptr(), native) };
        let Some(pointer) = NonNull::new(pointer) else {
            return Err(WhisperError::NullVadContext {
                path: model.to_path_buf(),
            });
        };
        // SAFETY: the pointer is live and not shared; whisper makes the
        // running state without clearing it.
        unsafe { (functions.vad_reset_state)(pointer.as_ptr()) };
        Ok(Self {
            pointer,
            library: Arc::clone(&library.inner),
        })
    }

    /// The chance that one [`Self::CHUNK_SAMPLES`] chunk of 16 kHz audio is
    /// speech, carrying on from the chunks before.
    ///
    /// # Errors
    /// [`WhisperError::VadChunkLength`] unless `chunk` is one chunk,
    /// [`WhisperError::VadDetect`] when whisper cannot run the detector,
    /// [`WhisperError::VadProbabilityCount`] when it gives other than one
    /// probability.
    pub(crate) fn detect_chunk(&mut self, chunk: &[f32]) -> Result<f32, WhisperError> {
        if chunk.len() != Self::CHUNK_SAMPLES {
            return Err(WhisperError::VadChunkLength {
                samples: chunk.len(),
            });
        }
        let functions = &self.library.functions;
        // SAFETY: the pointer is live and borrowed alone; chunk holds 512
        // readable values for the whole call (512 fits a C int).
        let detected = unsafe {
            (functions.vad_detect_speech_no_reset)(self.pointer.as_ptr(), chunk.as_ptr(), 512)
        };
        if !detected {
            return Err(WhisperError::VadDetect);
        }
        // SAFETY: the pointer is live; the call only reads the count.
        let actual: c_int = unsafe { (functions.vad_n_probs)(self.pointer.as_ptr()) };
        if actual != 1 {
            return Err(WhisperError::VadProbabilityCount { actual });
        }
        // SAFETY: the pointer is live; the call only reads the buffer's
        // address.
        let probabilities = unsafe { (functions.vad_probs)(self.pointer.as_ptr()) };
        let Some(probabilities) = NonNull::new(probabilities) else {
            return Err(WhisperError::VadDetect);
        };
        // SAFETY: whisper holds one written float there until the next
        // call, which cannot run while `self` is borrowed here.
        Ok(unsafe { probabilities.as_ptr().read() })
    }
}

impl Drop for VadContext {
    fn drop(&mut self) {
        // SAFETY: the pointer came from whisper_vad_init_from_file_with_params,
        // is freed only here, and self.library keeps the library loaded.
        unsafe {
            (self.library.functions.vad_free)(self.pointer.as_ptr());
        }
    }
}
