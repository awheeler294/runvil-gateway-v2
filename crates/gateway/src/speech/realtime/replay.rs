//! Test-only: replays a scripted take through a whole hypothesis session
//! on a scripted runtime, and compares what it sends with saved results
//! (S-23.7, C-9.3). Ported from Vinnie's
//! `stt/api/src/test_fixtures/replay.rs`, with his 9 `scripted-*` scripts
//! and their saved results in `replay/fixtures/`, kept unchanged.
//!
//! Audio is made from the script's speech layout and appended only as far
//! as each event needs, so the take closes a natural final while its event
//! runs; the take hears speech through a detector scripted from the same
//! layout. Each tick runs the session's interim scheduling and stamps its
//! hypothesis with the tick's `at_ms`; each natural final, once applied,
//! sends the session's update for landed text, stamped with its `at_ms`.

#[path = "replay/script.rs"]
mod script;

use std::ops::Range;
use std::time::Duration;

use base64::Engine as _;

use super::result_mailbox::{ItemFailure, ItemResult};
use super::session::Session;
use super::session::fixture::{finish, on, runtime_with};
use crate::speech::engine::SpeechDetector;
use crate::speech::engine::scripted::{ScriptedDecoder, ScriptedModelFactory};
use crate::speech::runtime::Runtime;
use crate::speech::segment::FRAME_SAMPLES;
use script::{ReplayError, ReplayFinal, ReplayOutcome, ReplayScript, ReplaySnapshot, ReplayTick};
use script::{SAMPLES_PER_MS, Step, millis_to_samples, speech_detector, speech_ranges, timeline};

const FRAME: u64 = FRAME_SAMPLES as u64;
const SPEECH_SAMPLE: i16 = 16_384;
const SETTLE_TIMEOUT: Duration = Duration::from_secs(5);
const HYPOTHESIS_UPDATE: &str = r#"{"type":"session.update","session":{"type":"transcription","include":["item.input_audio_transcription.hypothesis"]}}"#;

/// One scripted take running through a session.
struct ReplayTake {
    session: Session,
    interim: ScriptedDecoder,
    final_decoder: ScriptedDecoder,
    speech: Vec<Range<u64>>,
    /// The detector the first append gives the take it starts.
    detector: Option<Box<dyn SpeechDetector>>,
    appended: u64,
    interim_decodes: usize,
    final_decodes: usize,
    snapshots: Vec<ReplaySnapshot>,
}

/// Replays `script`: the hypotheses sent and the completed text.
async fn run(script: &ReplayScript) -> Result<ReplayOutcome, ReplayError> {
    let (steps, commit) = timeline(script)?;
    let speech = speech_ranges(script, commit.sample_end)?;
    let (interim, final_decoder) = (ScriptedDecoder::default(), ScriptedDecoder::default());
    let factory = ScriptedModelFactory::new(interim.clone()).with_final(final_decoder.clone());
    let runtime: Runtime = runtime_with(
        factory,
        std::sync::Arc::default(),
        Vec::new(),
        script.window_seconds,
    );
    let mut session = on(&runtime);
    session
        .update_text(HYPOTHESIS_UPDATE)
        .map_err(|_| ReplayError::InvalidScript("the update is refused".to_owned()))?;
    let mut take = ReplayTake {
        session,
        interim,
        final_decoder,
        detector: Some(speech_detector(&speech)),
        speech,
        appended: 0,
        interim_decodes: 0,
        final_decodes: 0,
        snapshots: Vec::new(),
    };
    let outcome = take.replay(&steps, commit).await;
    finish(runtime, take.session).await;
    outcome
}

impl ReplayTake {
    async fn replay(
        &mut self,
        steps: &[Step<'_>],
        commit: &ReplayFinal,
    ) -> Result<ReplayOutcome, ReplayError> {
        for step in steps {
            match step {
                Step::Tick(tick) => self.tick(tick).await?,
                Step::Final(natural) => self.natural_final(natural, commit.sample_end).await?,
            }
        }
        let completed = self.commit_final(commit).await?;
        Ok(ReplayOutcome {
            snapshots: std::mem::take(&mut self.snapshots),
            completed,
        })
    }

    async fn tick(&mut self, tick: &ReplayTick) -> Result<(), ReplayError> {
        let at_ms = tick.at_ms;
        let end = millis_to_samples(tick.audio_end_ms);
        self.append_to(at_ms, end)?;
        if self.segment_closed() {
            return Err(diverged(
                at_ms,
                format!("audio through sample {end} closed a final segment before its final ran"),
            ));
        }
        self.interim.push_text(tick.transcript.clone());
        self.session.schedule_interim()?;
        let event = self.session.finish_interim().await?;
        let requests = self.interim.requests();
        let Some([request]) = requests.get(self.interim_decodes..) else {
            return Err(diverged(at_ms, "the take did not decode the tick's window"));
        };
        self.interim_decodes += 1;
        let decoded = sample_count(request.samples());
        if decoded != millis_to_samples(tick.audio_end_ms.saturating_sub(tick.audio_start_ms)) {
            return Err(diverged(
                at_ms,
                format!(
                    "the tick expects a window starting at {} ms, but the take decoded one starting at {} ms",
                    tick.audio_start_ms,
                    end.saturating_sub(decoded) / SAMPLES_PER_MS
                ),
            ));
        }
        if let Some(event) = event {
            self.snapshots.push(snapshot(at_ms, &event)?);
        }
        Ok(())
    }

    async fn natural_final(&mut self, step: &ReplayFinal, limit: u64) -> Result<(), ReplayError> {
        let at_ms = step.at_ms;
        self.script_final(step);
        while !self.segment_closed() {
            if self.appended >= limit {
                return Err(diverged(
                    at_ms,
                    format!(
                        "the take closed no segment through the commit at sample {limit}; samples {}..{} need trailing silence to close them",
                        step.sample_start, step.sample_end
                    ),
                ));
            }
            let next = (self.appended / FRAME + 1) * FRAME;
            self.append_to(at_ms, next.min(limit))?;
        }
        self.settle(at_ms).await?;
        self.verify_final(step)?;
        let covered = self.session.input().map_or(0, |input| {
            let (finalized, unresolved) = input.take().coverage();
            unresolved.map_or(finalized, |range| range.end)
        });
        if covered != step.sample_end {
            return Err(diverged(
                at_ms,
                format!(
                    "the final expects audio through sample {} finalized or awaiting the next final's overlap, but the take covers through sample {covered}",
                    step.sample_end
                ),
            ));
        }
        if let Some(event) = self.session.finalized_update()? {
            self.snapshots.push(snapshot(at_ms, &event)?);
        }
        Ok(())
    }

    async fn commit_final(&mut self, step: &ReplayFinal) -> Result<String, ReplayError> {
        let at_ms = step.at_ms;
        self.append_to(at_ms, step.sample_end)?;
        if self.segment_closed() {
            return Err(diverged(
                at_ms,
                format!(
                    "audio before the commit at sample {} closed a segment no final covers",
                    step.sample_end
                ),
            ));
        }
        self.script_final(step);
        let receipt = self.session.commit()?;
        self.session.finish_finalization(&receipt.item_id).await?;
        match self.session.drain_results().into_iter().next() {
            Some(ItemResult::Completed { transcript, .. }) => {
                self.verify_final(step)?;
                Ok(transcript)
            }
            Some(ItemResult::Failed { failure, .. }) => {
                let (ItemFailure::Precommit(cause) | ItemFailure::Transcription(cause)) = failure;
                Err(diverged(
                    at_ms,
                    format!("the committed take failed: {cause}"),
                ))
            }
            None => Err(diverged(at_ms, "the commit produced no result")),
        }
    }

    fn append_to(&mut self, at_ms: u64, target: u64) -> Result<(), ReplayError> {
        if target < self.appended {
            return Err(diverged(
                at_ms,
                format!(
                    "the event needs audio through sample {target}, but audio through sample {} is already appended",
                    self.appended
                ),
            ));
        }
        if target > self.appended {
            let payload = pcm_payload(&self.speech, self.appended..target);
            match self.detector.take() {
                Some(detector) => self.session.append_detecting(&payload, detector)?,
                None => self.session.append_base64(&payload)?,
            }
            self.appended = target;
        }
        Ok(())
    }

    fn pending_final_segments(&self) -> usize {
        self.session
            .input()
            .map_or(0, |input| input.take().pending_final_segments())
    }

    fn segment_closed(&self) -> bool {
        self.pending_final_segments() > 0
            || self.final_decoder.requests().len() > self.final_decodes
    }

    async fn settle(&self, at_ms: u64) -> Result<(), ReplayError> {
        tokio::time::timeout(SETTLE_TIMEOUT, async {
            while self.pending_final_segments() > 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .map_err(|_| diverged(at_ms, "the final decode did not settle"))
    }

    /// Queues the final's text, unless it scripts a range the take skips.
    fn script_final(&self, step: &ReplayFinal) {
        if !step.text.is_empty() {
            self.final_decoder.push_text(step.text.clone());
        }
    }

    fn verify_final(&mut self, step: &ReplayFinal) -> Result<(), ReplayError> {
        let requests = self.final_decoder.requests();
        let decodes = requests.get(self.final_decodes..).unwrap_or_default();
        let expected = step.sample_end.saturating_sub(step.sample_start);
        let range = format!("samples {}..{}", step.sample_start, step.sample_end);
        if step.text.is_empty() {
            return match decodes {
                [] => Ok(()),
                _ => Err(diverged(
                    step.at_ms,
                    format!(
                        "the final skips {range}, but the take ran {} final decodes",
                        decodes.len()
                    ),
                )),
            };
        }
        match decodes {
            [request] if sample_count(request.samples()) == expected => {
                self.final_decodes += 1;
                Ok(())
            }
            [request] => Err(diverged(
                step.at_ms,
                format!(
                    "the final expects {range} ({expected} samples) decoded, but the take decoded {} samples",
                    sample_count(request.samples())
                ),
            )),
            _ => Err(diverged(
                step.at_ms,
                format!(
                    "the final expects one decode of {range}, but the take ran {} final decodes",
                    decodes.len()
                ),
            )),
        }
    }
}

/// The 24 kHz PCM16 input for the 16 kHz samples in `output`: loud inside
/// the `speech` runs and silent outside them.
fn pcm_payload(speech: &[Range<u64>], output: Range<u64>) -> String {
    let bytes = (input_samples(output.start)..input_samples(output.end))
        .flat_map(|input| {
            let position = input / 3 * 2 + u64::from(input % 3 != 0);
            let loud = speech.iter().any(|run| run.contains(&position));
            if loud { SPEECH_SAMPLE } else { 0 }.to_le_bytes()
        })
        .collect::<Vec<_>>();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The input samples whose resampling gives the first `output` 16 kHz
/// samples: output `2k` comes with input `3k`, `2k + 1` with `3k + 2`.
const fn input_samples(output: u64) -> u64 {
    output / 2 * 3 + output % 2
}

fn snapshot(at_ms: u64, event: &super::wire::ServerEvent) -> Result<ReplaySnapshot, ReplayError> {
    let mut fields = serde_json::to_value(event)?;
    let object = fields
        .as_object_mut()
        .ok_or_else(|| ReplayError::InvalidScript("an update is not a JSON object".to_owned()))?;
    for key in ["event_id", "type", "item_id", "content_index"] {
        object.remove(key);
    }
    object.insert("at_ms".to_owned(), at_ms.into());
    Ok(serde_json::from_value(fields)?)
}

fn sample_count(samples: &[f32]) -> u64 {
    u64::try_from(samples.len()).unwrap_or(u64::MAX)
}

fn diverged(at_ms: u64, detail: impl Into<String>) -> ReplayError {
    ReplayError::Diverged {
        at_ms,
        detail: detail.into(),
    }
}

#[cfg(test)]
#[path = "replay-tests.rs"]
mod tests;
