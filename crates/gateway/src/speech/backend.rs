//! The whisper back end (S-23.2, S-23.3, S-23.7): the decoders the speech
//! workers ([`crate::speech::engine`]) run, one per role, on the binding
//! ([`crate::speech::whisper`]), and the Silero detector. Ported from
//! Vinnie's `stt/backend-whisper` (spec R-95).
//!
//! An interim-only profile (S-23.3; the owner's answer to PLAN-32.md
//! question 1) loads the interim model's file a second time for the final
//! role, so a whisper runtime always has both workers.
//!
//! Each decoder is built on its worker's thread: it reads the model file
//! once (showing its percent in the progress summary while the load holds
//! it), loads it, and runs one discarded pass before it is ready.

mod guard;
mod profile;
mod prompt;
mod silero;
mod warm_up;
mod words;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use guard::{TokenStats, guard_interim};
use profile::{RoleProfile, available_cores};
pub(crate) use prompt::MAX_PROMPT_CHARS;
use prompt::{GLOSSARY_TOKEN_BUDGET, final_prompt, fit_glossary, interim_prompt, sanitize_prompt};
use words::pass_word_ends;

use crate::progress::{Progress, Summary};
use crate::speech::engine::{
    DecodeMode, DecodeOutput, DecodeRequest, Decoder, EnginePolicy, ModelFactory, TranscribeError,
};
use crate::speech::whisper::{
    FullParams, SamplingStrategy, WhisperContext, WhisperError, WhisperLibrary, WhisperState,
};

/// How much of a model file is read at once while warming it.
const PREWARM_CHUNK: usize = 4 * 1024 * 1024;

/// The runtime's library, the speech models' files, the interim window and
/// the load's progress.
#[derive(Debug, Clone)]
pub(crate) struct WhisperConfig {
    library: PathBuf,
    interim_model: PathBuf,
    final_model: Option<PathBuf>,
    /// `[stt] window_seconds`, which sizes the interim passes.
    window_seconds: u64,
    /// The progress summary, held weakly: a decoder still loading after the
    /// load gave up (its start-up limit) writes nothing.
    progress: Option<Weak<Progress>>,
}

impl WhisperConfig {
    /// The library at `library`, the interim model, the final model (none:
    /// the interim model's file again), the window, and the progress
    /// summary while the load holds it.
    pub(crate) fn new(
        library: PathBuf,
        interim_model: PathBuf,
        final_model: Option<PathBuf>,
        window_seconds: u64,
        progress: Option<Weak<Progress>>,
    ) -> Self {
        Self {
            library,
            interim_model,
            final_model,
            window_seconds,
            progress,
        }
    }

    /// The model file `mode`'s worker loads (S-23.3).
    fn model(&self, mode: DecodeMode) -> &Path {
        match (mode, &self.final_model) {
            (DecodeMode::Final, Some(path)) => path,
            _ => &self.interim_model,
        }
    }

    /// The progress summary while the load still holds it.
    fn live_progress(&self) -> Option<Arc<Progress>> {
        self.progress.as_ref().and_then(Weak::upgrade)
    }
}

/// Makes the whisper decoders, once the library has opened.
#[derive(Debug)]
pub(crate) struct WhisperModelFactory {
    config: WhisperConfig,
    library: WhisperLibrary,
}

impl WhisperModelFactory {
    /// Checks the model files are there, opens the library and sends its
    /// log lines to the Gateway's log.
    ///
    /// # Errors
    /// [`TranscribeError::LoadModel`] naming a missing model file, or
    /// [`TranscribeError::InitializeBackend`] when the library is refused.
    pub(crate) fn new(config: WhisperConfig) -> Result<Self, TranscribeError> {
        for mode in [DecodeMode::Interim, DecodeMode::Final] {
            require_model_file(config.model(mode))?;
        }
        let library =
            WhisperLibrary::load(&config.library).map_err(TranscribeError::initialize_backend)?;
        library.set_log_callback();
        Ok(Self { config, library })
    }

    /// The opened library, which also runs the Silero detector and says
    /// whether it uses a graphics card.
    pub(crate) fn library(&self) -> &WhisperLibrary {
        &self.library
    }
}

impl ModelFactory for WhisperModelFactory {
    fn create(&self, mode: DecodeMode) -> Result<Box<dyn Decoder>, TranscribeError> {
        let cores = available_cores();
        let profile = match mode {
            DecodeMode::Interim => RoleProfile::interim(self.config.window_seconds, cores),
            DecodeMode::Final => RoleProfile::final_pass(cores),
        };
        let path = self.config.model(mode);
        let progress = self.config.live_progress();
        let mut decoder =
            WhisperDecoder::load(&self.library, path, mode, profile, progress.as_deref())?;
        decoder
            .warm_up()
            .map_err(|source| load_model_error(path, source))?;
        Ok(Box::new(decoder))
    }
}

/// One loaded speech model and its decoding state.
#[derive(Debug)]
struct WhisperDecoder {
    context: WhisperContext,
    state: WhisperState,
    profile: RoleProfile,
    /// Whether this role has already warned that the vocabulary was cut:
    /// once per loaded runtime and role, not on every pass (S-23.2).
    vocabulary_warned: bool,
}

impl WhisperDecoder {
    fn load(
        library: &WhisperLibrary,
        path: &Path,
        mode: DecodeMode,
        profile: RoleProfile,
        progress: Option<&Progress>,
    ) -> Result<Self, TranscribeError> {
        prewarm(path, mode, progress)?;
        say(
            progress,
            format!("Starting the {} speech model", role(mode)),
        );
        let context =
            WhisperContext::new(library, path).map_err(|source| load_model_error(path, source))?;
        let state = context
            .create_state()
            .map_err(|source| load_model_error(path, source))?;
        Ok(Self {
            context,
            state,
            profile,
            vocabulary_warned: false,
        })
    }
}

impl Decoder for WhisperDecoder {
    fn decode(&mut self, request: DecodeRequest) -> Result<DecodeOutput, TranscribeError> {
        let final_pass = request.mode() == DecodeMode::Final;
        if final_pass
            && (request.samples().len() < EnginePolicy::MIN_WINDOW_SAMPLES
                || EnginePolicy::is_silence(request.samples()))
        {
            return Ok(DecodeOutput::default());
        }
        let prompt = if final_pass {
            let glossary = fit_glossary(
                &self.context,
                request.guidance(),
                GLOSSARY_TOKEN_BUDGET,
                &mut self.vocabulary_warned,
            );
            Some(final_prompt(
                &self.context,
                glossary.as_deref(),
                request.finalized(),
            ))
        } else {
            interim_prompt(
                &self.context,
                request.guidance(),
                &mut self.vocabulary_warned,
            )
        };
        let text = transcribe_blocking(
            &mut self.state,
            request.samples(),
            prompt.as_deref(),
            &self.profile,
            request.cancellation(),
        )?;
        let word_ends = if self.profile.token_timestamps {
            pass_word_ends(&self.state, request.samples().len())
                .map_err(TranscribeError::inference)?
        } else {
            Vec::new()
        };
        let text = guard_role(request.mode(), text, || token_stats(&self.state))
            .map_err(TranscribeError::inference)?;
        // A guard that drops or collapses words leaves the ends unmatched,
        // and the output then drops them.
        Ok(DecodeOutput::with_word_ends(text, word_ends))
    }
}

/// `text` from a pass in `mode`: a final pass keeps it without reading
/// `stats`; an interim pass goes through the guard.
fn guard_role(
    mode: DecodeMode,
    text: String,
    stats: impl FnOnce() -> Result<TokenStats, WhisperError>,
) -> Result<String, WhisperError> {
    if mode == DecodeMode::Final {
        return Ok(text);
    }
    Ok(guard_interim(&text, stats()?))
}

/// The token stats of `state`'s latest pass.
fn token_stats(state: &WhisperState) -> Result<TokenStats, WhisperError> {
    let mut segments = Vec::new();
    for segment in 0..state.segment_count() {
        let tokens = (0..state.token_count(segment)?)
            .map(|token| state.token_probability(segment, token))
            .collect::<Result<Vec<_>, _>>()?;
        segments.push((state.segment_no_speech_probability(segment)?, tokens));
    }
    Ok(TokenStats::from_segments(segments))
}

fn require_model_file(path: &Path) -> Result<(), TranscribeError> {
    let metadata = std::fs::metadata(path).map_err(|source| load_model_error(path, source))?;
    if metadata.is_file() {
        Ok(())
    } else {
        Err(load_model_error(
            path,
            std::io::Error::other("the model path is not a file"),
        ))
    }
}

fn load_model_error(
    path: &Path,
    source: impl std::error::Error + Send + Sync + 'static,
) -> TranscribeError {
    TranscribeError::load_model(path.to_path_buf(), source)
}

/// `mode` in the words of the Profiles page (the owner's approved sketch).
fn role(mode: DecodeMode) -> &'static str {
    match mode {
        DecodeMode::Interim => "fast",
        DecodeMode::Final => "accurate",
    }
}

/// Shows `text` as busy in `progress`, if any.
fn say(progress: Option<&Progress>, text: String) {
    if let Some(progress) = progress {
        progress.set(Summary { busy: true, text });
    }
}

/// Reads the model file once so the system has it cached before whisper
/// loads it, showing the percent read in `progress` at each whole percent.
fn prewarm(
    path: &Path,
    mode: DecodeMode,
    progress: Option<&Progress>,
) -> Result<(), TranscribeError> {
    let total = std::fs::metadata(path)
        .map_err(|source| load_model_error(path, source))?
        .len();
    let mut file = std::fs::File::open(path).map_err(|source| load_model_error(path, source))?;
    let mut buffer = vec![0u8; PREWARM_CHUNK];
    let mut done = 0u64;
    let mut last_percent = None;
    say(progress, format!("Reading the {} speech model", role(mode)));
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|source| load_model_error(path, source))?;
        if read == 0 {
            break;
        }
        done = done.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        if let Some(percent) = done.saturating_mul(100).checked_div(total) {
            let percent = percent.min(100);
            if last_percent != Some(percent) {
                last_percent = Some(percent);
                say(
                    progress,
                    format!("Reading the {} speech model ({percent}%)", role(mode)),
                );
            }
        }
    }
    Ok(())
}

/// Runs one whisper pass, which `cancellation` ends early once it reads
/// true. whisper first reads the flag after an encoder pass, which takes
/// seconds on the processor build, so a pass already cancelled when its
/// worker takes it fails before whisper starts.
fn transcribe_blocking(
    state: &mut WhisperState,
    samples: &[f32],
    prompt: Option<&str>,
    profile: &RoleProfile,
    cancellation: Option<&Arc<AtomicBool>>,
) -> Result<String, TranscribeError> {
    if cancellation.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        return Err(TranscribeError::inference(std::io::Error::other(
            "decode cancelled before whisper started: its cancellation flag is set",
        )));
    }
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params
        .set_language("en")
        .map_err(TranscribeError::inference)?;
    params.set_translate(false);
    params.set_no_context(true);
    params.set_no_timestamps(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    profile.apply(&mut params, samples.len());
    if let Some(flag) = cancellation {
        params.set_abort_flag(Arc::clone(flag));
    }
    if let Some(prompt) = prompt {
        let prompt = sanitize_prompt(prompt);
        if !prompt.is_empty() {
            params
                .set_initial_prompt(&prompt)
                .map_err(TranscribeError::inference)?;
        }
    }
    state
        .full(&params, samples)
        .map_err(TranscribeError::inference)?;
    let mut text = String::new();
    for segment in 0..state.segment_count() {
        text.push_str(
            &state
                .segment_text(segment)
                .map_err(TranscribeError::inference)?,
        );
    }
    Ok(text.trim().to_owned())
}

#[cfg(test)]
#[path = "backend-tests.rs"]
mod tests;
