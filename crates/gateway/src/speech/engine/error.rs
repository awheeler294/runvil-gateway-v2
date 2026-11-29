//! The speech workers' failures, and the detector's.

use std::path::PathBuf;

/// Boxed back-end failure.
type Source = Box<dyn std::error::Error + Send + Sync>;

/// A failure to start the speech workers or to decode.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TranscribeError {
    /// The back end could not start.
    #[error("initialize transcription backend")]
    InitializeBackend(#[source] Source),
    /// A speech model could not be loaded.
    #[error("load transcription model {}", path.display())]
    LoadModel {
        /// The model's path.
        path: PathBuf,
        /// The back end's failure.
        #[source]
        source: Source,
    },
    /// A worker thread could not be started.
    #[error("spawn transcription worker")]
    SpawnWorker(#[source] std::io::Error),
    /// The decoder failed on a stretch of audio.
    #[error("transcribe audio window")]
    Inference(#[source] Source),
    /// The worker has ended.
    #[error("transcription worker exited")]
    WorkerGone,
    /// The worker already holds 8 waiting passes.
    #[error("transcription worker queue is full")]
    Overloaded,
    /// Loading or decoding panicked on the worker.
    #[error("transcription worker panicked")]
    WorkerPanicked,
    /// The interim model did not load within the start-up limit.
    #[error("interim transcription worker startup timed out")]
    InterimStartupTimedOut,
    /// The final model did not load within the start-up limit.
    #[error("final transcription worker startup timed out")]
    FinalStartupTimedOut,
    /// Both workers failed to start.
    #[error("multiple transcription workers failed during startup")]
    StartupFailures {
        /// The interim worker's failure, then the final's.
        failures: Vec<TranscribeError>,
    },
    /// A worker had panicked when shutdown joined it.
    #[error("transcription worker panicked during shutdown")]
    ShutdownPanicked,
    /// The workers' settings are not usable.
    #[error("invalid STT configuration: {0}")]
    InvalidConfig(String),
}

impl TranscribeError {
    /// The back end's start-up failure.
    pub(crate) fn initialize_backend(
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::InitializeBackend(Box::new(source))
    }

    /// The back end's failure to load the model at `path`.
    pub(crate) fn load_model(
        path: PathBuf,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::LoadModel {
            path,
            source: Box::new(source),
        }
    }

    /// The back end's failure to decode.
    pub(crate) fn inference(source: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Inference(Box::new(source))
    }
}

/// A failure to load the voice-activity detector or to judge a chunk.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DetectorError {
    /// The detector's model could not be loaded.
    #[error("load speech detector: {0}")]
    Load(String),
    /// A chunk could not be judged.
    #[error("classify speech chunk: {0}")]
    Inference(String),
}

impl DetectorError {
    /// The detector's failure to load.
    pub(crate) fn load(message: impl Into<String>) -> Self {
        Self::Load(message.into())
    }

    /// The detector's failure on a chunk.
    pub(crate) fn inference(message: impl Into<String>) -> Self {
        Self::Inference(message.into())
    }
}
