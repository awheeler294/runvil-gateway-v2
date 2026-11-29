//! Opening the library and finding its functions.

use std::ffi::CStr;
use std::fmt;
use std::io;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

use super::{WhisperError, log, raw};

/// The whisper.cpp functions the binding calls.
#[derive(Clone, Copy)]
pub(crate) struct Functions {
    pub(crate) context_default_params: raw::ContextDefaultParams,
    pub(crate) init_from_file_with_params: raw::InitFromFileWithParams,
    pub(crate) init_state: raw::InitState,
    pub(crate) tokenize: raw::Tokenize,
    pub(crate) full_default_params: raw::FullDefaultParams,
    pub(crate) full_with_state: raw::FullWithState,
    pub(crate) full_n_segments_from_state: raw::FullNSegmentsFromState,
    pub(crate) full_get_segment_text_from_state: raw::FullGetSegmentTextFromState,
    pub(crate) full_get_segment_no_speech_prob_from_state: raw::FullGetSegmentNoSpeechProbFromState,
    pub(crate) full_n_tokens_from_state: raw::FullNTokensFromState,
    pub(crate) full_get_token_text_from_state: raw::FullGetTokenTextFromState,
    pub(crate) full_get_token_data_from_state: raw::FullGetTokenDataFromState,
    print_system_info: raw::PrintSystemInfo,
    pub(crate) free: raw::Free,
    pub(crate) free_state: raw::FreeState,
    log_set: raw::LogSet,
    pub(crate) vad_default_context_params: raw::VadDefaultContextParams,
    pub(crate) vad_init_from_file_with_params: raw::VadInitFromFileWithParams,
    pub(crate) vad_detect_speech_no_reset: raw::VadDetectSpeechNoReset,
    pub(crate) vad_reset_state: raw::VadResetState,
    pub(crate) vad_n_probs: raw::VadNProbs,
    pub(crate) vad_probs: raw::VadProbs,
    pub(crate) vad_free: raw::VadFree,
}

impl Functions {
    fn load(library: &libloading::Library) -> Result<Self, WhisperError> {
        Ok(Self {
            context_default_params: symbol(library, "whisper_context_default_params")?,
            init_from_file_with_params: symbol(library, "whisper_init_from_file_with_params")?,
            init_state: symbol(library, "whisper_init_state")?,
            tokenize: symbol(library, "whisper_tokenize")?,
            full_default_params: symbol(library, "whisper_full_default_params")?,
            full_with_state: symbol(library, "whisper_full_with_state")?,
            full_n_segments_from_state: symbol(library, "whisper_full_n_segments_from_state")?,
            full_get_segment_text_from_state: symbol(
                library,
                "whisper_full_get_segment_text_from_state",
            )?,
            full_get_segment_no_speech_prob_from_state: symbol(
                library,
                "whisper_full_get_segment_no_speech_prob_from_state",
            )?,
            full_n_tokens_from_state: symbol(library, "whisper_full_n_tokens_from_state")?,
            full_get_token_text_from_state: symbol(
                library,
                "whisper_full_get_token_text_from_state",
            )?,
            full_get_token_data_from_state: symbol(
                library,
                "whisper_full_get_token_data_from_state",
            )?,
            print_system_info: symbol(library, "whisper_print_system_info")?,
            free: symbol(library, "whisper_free")?,
            free_state: symbol(library, "whisper_free_state")?,
            log_set: symbol(library, "whisper_log_set")?,
            vad_default_context_params: symbol(library, "whisper_vad_default_context_params")?,
            vad_init_from_file_with_params: symbol(
                library,
                "whisper_vad_init_from_file_with_params",
            )?,
            vad_detect_speech_no_reset: symbol(library, "whisper_vad_detect_speech_no_reset")?,
            vad_reset_state: symbol(library, "whisper_vad_reset_state")?,
            vad_n_probs: symbol(library, "whisper_vad_n_probs")?,
            vad_probs: symbol(library, "whisper_vad_probs")?,
            vad_free: symbol(library, "whisper_vad_free")?,
        })
    }
}

/// The function `name` of `library`, as the declaration `T`.
fn symbol<T: Copy>(library: &libloading::Library, name: &'static str) -> Result<T, WhisperError> {
    // SAFETY: T is b4938's function-pointer declaration for `name` (the
    // table above pairs them), and the pointer is copied while `library`
    // stays open in `LibraryInner`, which every user of it keeps alive.
    let found = unsafe { library.get::<T>(name.as_bytes()) };
    found
        .map(|function| *function)
        .map_err(|source| WhisperError::LoadSymbol {
            symbol: name,
            source: io::Error::other(source),
        })
}

/// The open library and its functions.
pub(crate) struct LibraryInner {
    pub(crate) functions: Functions,
    _library: libloading::Library,
}

impl fmt::Debug for LibraryInner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LibraryInner").finish_non_exhaustive()
    }
}

/// One opened whisper.cpp library. Copies share it; every model, state and
/// detector keeps a copy, so the library stays loaded while any of them
/// lives.
#[derive(Clone, Debug)]
pub(crate) struct WhisperLibrary {
    pub(crate) inner: Arc<LibraryInner>,
}

impl WhisperLibrary {
    /// Opens the library at `path` and finds every function the binding
    /// calls. Blocks its thread.
    ///
    /// # Errors
    /// [`WhisperError::OpenLibrary`] when the system cannot open it,
    /// [`WhisperError::LoadSymbol`] when it is not whisper.cpp b4938.
    pub(crate) fn load(path: &Path) -> Result<Self, WhisperError> {
        let library = open(path).map_err(|source| WhisperError::OpenLibrary {
            path: path.to_path_buf(),
            source,
        })?;
        let functions = Functions::load(&library)?;
        Ok(Self {
            inner: Arc::new(LibraryInner {
                functions,
                _library: library,
            }),
        })
    }

    /// Whether the library runs on a graphics card (a CUDA or Metal build),
    /// from its system line.
    ///
    /// # Errors
    /// [`WhisperError::NullSystemInfo`] when whisper gives no system line.
    pub(crate) fn gpu_available(&self) -> Result<bool, WhisperError> {
        // SAFETY: the function takes nothing and gives a null-terminated
        // string the library owns, copied before this call returns.
        let text = unsafe { (self.inner.functions.print_system_info)() };
        let Some(text) = NonNull::new(text.cast_mut()) else {
            return Err(WhisperError::NullSystemInfo);
        };
        // SAFETY: whisper_print_system_info gives a null-terminated string
        // that lives as long as the library; it is not null (checked above).
        let text = unsafe { CStr::from_ptr(text.as_ptr()) };
        Ok(system_info_has_gpu(&text.to_string_lossy()))
    }

    /// Sends whisper's and ggml's log lines into the Gateway's log (target
    /// `whisper_cpp`) instead of the standard error. whisper keeps one
    /// callback for the whole process, so calling this again changes
    /// nothing.
    pub(crate) fn set_log_callback(&self) {
        // SAFETY: the bridge is an `extern "C" fn` with b4938's
        // `ggml_log_callback` signature; it never unwinds and reads no
        // user data, so a null user data is valid.
        unsafe {
            (self.inner.functions.log_set)(log::TRACING_BRIDGE, std::ptr::null_mut());
        }
    }
}

/// On Windows the library's own dependencies are looked for only beside it
/// and in System32.
#[cfg(windows)]
fn open(path: &Path) -> Result<libloading::Library, io::Error> {
    use libloading::os::windows::{
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library,
    };

    let absolute = path.canonicalize()?;
    let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
    // SAFETY: the absolute path is what LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
    // needs; LibraryInner keeps the handle open for every copied function
    // and every whisper object made with them.
    let library =
        unsafe { Library::load_with_flags(&absolute, flags) }.map_err(io::Error::other)?;
    Ok(library.into())
}

#[cfg(not(windows))]
fn open(path: &Path) -> Result<libloading::Library, io::Error> {
    // SAFETY: LibraryInner keeps the handle open for every copied function
    // and every whisper object made with them.
    unsafe { libloading::Library::new(path) }.map_err(io::Error::other)
}

/// Whether a system line names a CUDA or Metal build.
pub(crate) fn system_info_has_gpu(info: &str) -> bool {
    let info = info.to_ascii_uppercase();
    ["CUDA = 1", "CUDA :", "METAL = 1", "METAL :"]
        .iter()
        .any(|marker| info.contains(marker))
}
