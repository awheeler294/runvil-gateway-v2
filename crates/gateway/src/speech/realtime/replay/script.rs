//! A replay script, what a replay gives, and the script's events in time
//! order. Ported from Vinnie's `stt/api/src/test_fixtures/replay-script.rs`.

use std::ops::Range;

use serde::Deserialize;

use crate::speech::engine::scripted::ScriptedDetector;
use crate::speech::engine::{EnginePolicy, SpeechDetector};
use crate::speech::realtime::session::SessionError;

pub(super) const SAMPLES_PER_MS: u64 = (EnginePolicy::SAMPLE_RATE / 1_000) as u64;

/// One scripted take: where its audio holds speech, the interim texts and
/// the accurate texts.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplayScript {
    /// The interim window in seconds; the Gateway's default when left out.
    #[serde(default = "default_window_seconds")]
    pub(super) window_seconds: u64,
    /// Half-open 16 kHz sample ranges with speech; the rest is silent.
    pub(super) speech_samples: Vec<[u64; 2]>,
    /// One interim text per tick.
    pub(super) ticks: Vec<ReplayTick>,
    /// The accurate texts in take order; the latest is the commit's.
    pub(super) finals: Vec<ReplayFinal>,
}

/// One interim tick: the interim pass's text for one window.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplayTick {
    /// When the pass's text is taken.
    pub(super) at_ms: u64,
    /// Where the window the take chooses starts.
    pub(super) audio_start_ms: u64,
    /// The audio appended before the tick, where its window ends.
    pub(super) audio_end_ms: u64,
    /// The interim pass's text.
    pub(super) transcript: String,
}

/// One accurate pass over a range the take finalizes.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplayFinal {
    /// When the pass is applied.
    pub(super) at_ms: u64,
    /// The first 16 kHz sample the take decodes for it.
    pub(super) sample_start: u64,
    /// The end of the decoded range, exclusive.
    pub(super) sample_end: u64,
    /// The pass's text, or empty for a range the take skips without one.
    pub(super) text: String,
}

/// One hypothesis event, as the saved results hold it.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplaySnapshot {
    /// The `at_ms` of the tick or natural final that sent it.
    pub(super) at_ms: u64,
    pub(super) revision: u64,
    pub(super) transcript: String,
    pub(super) finalized: String,
    pub(super) agreed: String,
    pub(super) tentative: String,
    pub(super) audio_start_ms: u64,
    pub(super) audio_end_ms: u64,
}

/// What a replayed take sent: its hypotheses and its completed text.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplayOutcome {
    pub(super) snapshots: Vec<ReplaySnapshot>,
    pub(super) completed: String,
}

/// Why a replay failed.
#[derive(Debug, thiserror::Error)]
pub(super) enum ReplayError {
    /// The script cannot describe one take.
    #[error("replay script is invalid: {0}")]
    InvalidScript(String),
    /// The take did not do what the script says.
    #[error("replay diverged from its script at {at_ms} ms: {detail}")]
    Diverged { at_ms: u64, detail: String },
    /// A session step failed.
    #[error(transparent)]
    Session(#[from] SessionError),
    /// An event did not read as a hypothesis.
    #[error(transparent)]
    Event(#[from] serde_json::Error),
}

pub(super) enum Step<'a> {
    Tick(&'a ReplayTick),
    Final(&'a ReplayFinal),
}

impl Step<'_> {
    const fn at_ms(&self) -> u64 {
        match self {
            Self::Tick(tick) => tick.at_ms,
            Self::Final(step) => step.at_ms,
        }
    }
}

/// Every event in time order, and the commit's final split off.
pub(super) fn timeline(
    script: &ReplayScript,
) -> Result<(Vec<Step<'_>>, &ReplayFinal), ReplayError> {
    if let Some(pair) = script
        .finals
        .windows(2)
        .find(|pair| pair[0].at_ms > pair[1].at_ms)
    {
        return Err(invalid(format!(
            "finals must be listed in ascending at_ms order; found the final at {} ms before the one at {} ms",
            pair[0].at_ms, pair[1].at_ms
        )));
    }
    let mut steps = script
        .ticks
        .iter()
        .map(Step::Tick)
        .chain(script.finals.iter().map(Step::Final))
        .collect::<Vec<_>>();
    steps.sort_by_key(Step::at_ms);
    if let Some(pair) = steps
        .windows(2)
        .find(|pair| pair[0].at_ms() == pair[1].at_ms())
    {
        return Err(invalid(format!(
            "two events share at_ms {}; every tick and final needs its own time",
            pair[0].at_ms()
        )));
    }
    let commit = match steps.pop() {
        Some(Step::Final(commit)) => commit,
        Some(Step::Tick(tick)) => {
            return Err(invalid(format!(
                "the latest event is the tick at {} ms; a take ends with its commit's final",
                tick.at_ms
            )));
        }
        None => return Err(invalid("the script has no events")),
    };
    for step in &steps {
        if let Step::Tick(tick) = step
            && (tick.audio_start_ms > tick.audio_end_ms
                || millis_to_samples(tick.audio_end_ms) > commit.sample_end)
        {
            return Err(invalid(format!(
                "the tick at {} ms needs audio_start_ms <= audio_end_ms <= the commit at sample {}, found {}..{} ms",
                tick.at_ms, commit.sample_end, tick.audio_start_ms, tick.audio_end_ms
            )));
        }
    }
    Ok((steps, commit))
}

pub(super) fn speech_ranges(
    script: &ReplayScript,
    commit_end: u64,
) -> Result<Vec<Range<u64>>, ReplayError> {
    script
        .speech_samples
        .iter()
        .map(|&[start, end]| {
            if start < end && end <= commit_end {
                Ok(start..end)
            } else {
                Err(invalid(format!(
                    "speech run {start}..{end} must be nonempty and end by the commit at sample {commit_end}"
                )))
            }
        })
        .collect()
}

/// A detector that hears speech exactly in `speech`, whatever the
/// synthesized audio's loudness.
pub(super) fn speech_detector(speech: &[Range<u64>]) -> Box<dyn SpeechDetector> {
    let index = |sample: u64| usize::try_from(sample).unwrap_or(usize::MAX);
    let runs = speech.iter().map(|run| (index(run.start), index(run.end)));
    Box::new(ScriptedDetector::new(runs))
}

pub(super) const fn millis_to_samples(millis: u64) -> u64 {
    millis.saturating_mul(SAMPLES_PER_MS)
}

const fn default_window_seconds() -> u64 {
    15
}

fn invalid(detail: impl Into<String>) -> ReplayError {
    ReplayError::InvalidScript(detail.into())
}
