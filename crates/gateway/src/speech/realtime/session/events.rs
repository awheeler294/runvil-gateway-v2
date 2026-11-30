//! The server events a session composes (C-9.3) and its interim passes
//! (S-23.7). Ported from Vinnie's `stt/api/src/realtime/session/route.rs`.

use super::state::{InterimTaskOutput, Session, SessionError};
use crate::speech::audio::AudioError;
use crate::speech::engine::{DecodeMode, DecodeRequest, EnginePolicy, TranscribeError};
use crate::speech::realtime::input::UncommittedInput;
use crate::speech::realtime::item::CommitReceipt;
use crate::speech::realtime::result_mailbox::{ItemFailure, ItemResult};
use crate::speech::realtime::wire::ServerEvent;
use crate::speech::take::{FinalizedRange, InterimSnapshot, token_spans};

/// Trailing agreed words a plain client receives only once later agreement
/// extends past them or the input commits, because an aligned final rewrite
/// can still revise them.
const STANDARD_HOLD_BACK_WORDS: usize = 2;

impl Session {
    pub(in crate::speech::realtime) fn created_event(&mut self) -> ServerEvent {
        ServerEvent::session_created(self.ids.event(), self.effective.clone())
    }

    pub(in crate::speech::realtime) fn updated_event(&mut self) -> ServerEvent {
        ServerEvent::session_updated(self.ids.event(), self.effective.clone())
    }

    pub(in crate::speech::realtime) fn cleared_event(&mut self) -> ServerEvent {
        ServerEvent::input_cleared(self.ids.event())
    }

    pub(in crate::speech::realtime) fn next_event_id(&mut self) -> String {
        self.ids.event()
    }

    /// Logs once, at error level, that the Gateway ended this session. The
    /// fields are ids, the error code and sample ranges; the line carries
    /// no transcript text and no audio.
    pub(in crate::speech::realtime) fn log_end(&self, code: &str, error: &SessionError) {
        let retained = self
            .input
            .as_ref()
            .map(|input| input.take().retained_range());
        tracing::error!(
            %error,
            code,
            item_id = self.input.as_ref().map_or("none", UncommittedInput::item_id),
            committed_items = ?self.committed.keys().collect::<Vec<_>>(),
            retained_start = retained.as_ref().map(|range| range.start),
            retained_end = retained.as_ref().map(|range| range.end),
            last_interim_end = self.last_interim_end,
            "the gateway ended a realtime session"
        );
    }

    /// Starts an interim pass over the latest window, unless one is in
    /// flight (the pass that reaps it catches up) or the window holds no
    /// new speech.
    pub(in crate::speech::realtime) fn schedule_interim(&mut self) -> Result<(), SessionError> {
        if self.interim_task.is_some() {
            self.missed_interim_tick = true;
            return Ok(());
        }
        // A commit or clear retires the task without a catch-up, so the next
        // attempt that finds none in flight retires the flag.
        self.missed_interim_tick = false;
        let Some(input) = self.input.as_ref() else {
            return Ok(());
        };
        let window = match input.take().interim_window(self.engine.window_samples()) {
            Ok(window) => window,
            Err(AudioError::BufferTooLong { .. }) => {
                // The window's copy does not fit the 30-second limit. The
                // next tick tries again, and a commit still transcribes.
                tracing::debug!(
                    item_id = %input.item_id(),
                    "skipped an interim tick: the PCM budget cannot hold the caption window"
                );
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        if window.samples.len() < EnginePolicy::MIN_WINDOW_SAMPLES
            || self.last_interim_end.is_some_and(|end| window.end <= end)
        {
            return Ok(());
        }
        let engine = self.engine.clone();
        let item_id = input.item_id().to_owned();
        let guidance = input.take().guidance().to_vec();
        let finalized = input.take().finalized();
        let epoch = self.begin_interim()?;
        self.last_interim_end = Some(window.end);
        let (samples, samples_owner) = window.samples.into_decode();
        self.interim_task = Some(tokio::spawn(async move {
            let request = DecodeRequest::new(DecodeMode::Interim, samples, guidance, finalized)
                .with_lifetime_guard(samples_owner);
            let transcript = engine.decode(request).await;
            InterimTaskOutput::Decode {
                epoch,
                item_id,
                segment_start: window.segment_start,
                audio_start: window.start,
                audio_end: window.end,
                transcript,
            }
        }));
        Ok(())
    }

    /// Schedules the interim pass a tick skipped while the pass this
    /// completion reaped was in flight.
    pub(in crate::speech::realtime) fn catch_up_interim(&mut self) -> Result<(), SessionError> {
        if self.missed_interim_tick {
            self.schedule_interim()
        } else {
            Ok(())
        }
    }

    pub(in crate::speech::realtime) fn accept_scheduled_interim(
        &mut self,
        output: InterimTaskOutput,
    ) -> Result<Option<ServerEvent>, SessionError> {
        let (epoch, item_id, segment_start, audio_start, audio_end, transcript) = match output {
            InterimTaskOutput::Decode {
                epoch,
                item_id,
                segment_start,
                audio_start,
                audio_end,
                transcript,
            } => (
                epoch,
                item_id,
                segment_start,
                audio_start,
                audio_end,
                transcript,
            ),
            #[cfg(test)]
            InterimTaskOutput::Fixture(..) => return Ok(None),
        };
        if self.current_epoch != Some(epoch) {
            return Ok(None);
        }
        let input = self.input.as_ref().ok_or(SessionError::NoInput)?;
        if input.item_id() != item_id {
            return Ok(None);
        }
        let transcript = match transcript {
            Ok(transcript) => transcript,
            Err(TranscribeError::Overloaded) => {
                tracing::debug!(
                    item_id = %item_id,
                    audio_start_ms = sample_millis(audio_start),
                    audio_end_ms = sample_millis(audio_end),
                    "skipped an interim tick: the transcription worker queue is full"
                );
                // The full queue never decoded this window, so the next
                // tick may submit it again.
                self.last_interim_end = None;
                return Ok(None);
            }
            Err(error) => return Err(SessionError::Inference(error)),
        };
        if transcript.text().is_empty() {
            return Ok(None);
        }
        let Some((snapshot, finalized)) = input.take().next_window_snapshot(
            transcript.text(),
            transcript.word_ends(),
            segment_start,
            audio_start,
            audio_end,
        ) else {
            return Ok(None);
        };
        self.take_update(item_id, snapshot, finalized, Some((audio_start, audio_end)))
    }

    /// The update for final outcomes that landed since the take's last
    /// update, so finalized text reaches the client while interim passes
    /// are skipped as silent, come back empty, or are rejected.
    pub(in crate::speech::realtime) fn finalized_update(
        &mut self,
    ) -> Result<Option<ServerEvent>, SessionError> {
        let Some(input) = self.input.as_ref() else {
            return Ok(None);
        };
        let Some((snapshot, finalized)) = input.take().refreshed_snapshot(self.shown_finalized_seq)
        else {
            return Ok(None);
        };
        let item_id = input.item_id().to_owned();
        self.take_update(item_id, snapshot, finalized, None)
    }

    /// Emits `snapshot` as a hypothesis, or as a plain client's delta.
    /// `window` is the interim window decoded for it; a hypothesis equal to
    /// the last one keeps its revision and is sent again for a new window.
    /// An update without one reports the empty span at the latest window's
    /// end and is sent only when it changes the hypothesis; before any
    /// hypothesis, an empty snapshot counts as unchanged.
    fn take_update(
        &mut self,
        item_id: String,
        snapshot: InterimSnapshot,
        finalized: FinalizedRange,
        window: Option<(u64, u64)>,
    ) -> Result<Option<ServerEvent>, SessionError> {
        self.shown_finalized_seq = finalized.seq;
        if let Some((_, end)) = window {
            self.hypothesis_window_end = end;
        }
        let input = self.input.as_ref().ok_or(SessionError::NoInput)?;
        if !input.snapshot().include_hypothesis() {
            return Ok(self.standard_delta(item_id, snapshot));
        }
        let changed = self
            .last_hypothesis
            .as_ref()
            .map_or(!snapshot.is_empty(), |last| last != &snapshot);
        if changed {
            self.hypothesis_revision = self.hypothesis_revision.saturating_add(1);
            self.last_hypothesis = Some(snapshot.clone());
        } else if window.is_none() || self.last_hypothesis.is_none() {
            return Ok(None);
        }
        let end = self.hypothesis_window_end;
        let (audio_start, audio_end) = window.unwrap_or((end, end));
        Ok(Some(ServerEvent::hypothesis(
            self.ids.event(),
            item_id,
            self.hypothesis_revision,
            snapshot,
            sample_millis(audio_start),
            sample_millis(audio_end),
        )))
    }

    fn standard_delta(
        &mut self,
        item_id: String,
        snapshot: InterimSnapshot,
    ) -> Option<ServerEvent> {
        let (_, finalized, agreed, _) = snapshot.into_parts();
        let stable_agreed_end = token_spans(&agreed)
            .into_iter()
            .rev()
            .nth(STANDARD_HOLD_BACK_WORDS)
            .map_or(0, |(_, _, end)| end);
        let stable_len = finalized.len() + stable_agreed_end;
        self.standard_interim_committed = finalized + &agreed;
        let delta = self
            .standard_interim_committed
            .get(..stable_len)?
            .strip_prefix(self.standard_interim_sent.as_str())
            .filter(|delta| !delta.is_empty())?
            .to_owned();
        self.standard_interim_sent.push_str(&delta);
        Some(ServerEvent::transcription_delta(
            self.ids.event(),
            item_id,
            delta,
        ))
    }

    /// The rest of a plain client's text at commit; the next input starts
    /// its hypotheses again at revision one.
    pub(in crate::speech::realtime) fn take_pending_interim(
        &mut self,
        item_id: &str,
    ) -> Option<ServerEvent> {
        self.hypothesis_revision = 0;
        self.last_hypothesis = None;
        self.shown_finalized_seq = 0;
        self.hypothesis_window_end = 0;
        let sent = std::mem::take(&mut self.standard_interim_sent);
        let committed = std::mem::take(&mut self.standard_interim_committed);
        let rest = committed
            .strip_prefix(sent.as_str())
            .filter(|rest| !rest.is_empty())?;
        Some(ServerEvent::transcription_delta(
            self.ids.event(),
            item_id.to_owned(),
            rest.to_owned(),
        ))
    }

    pub(in crate::speech::realtime) fn committed_events(
        &mut self,
        receipt: &CommitReceipt,
    ) -> [ServerEvent; 2] {
        ServerEvent::committed(
            self.ids.event(),
            self.ids.event(),
            receipt.item_id.clone(),
            receipt.previous_item_id.clone(),
        )
    }

    /// The events of the results held: each item's text, or S-23.10's
    /// fixed failure (its cause goes to the log).
    pub(in crate::speech::realtime) fn drain_events(&mut self) -> Vec<ServerEvent> {
        self.drain_results()
            .into_iter()
            .map(|result| self.item_event(result))
            .collect()
    }

    fn item_event(&mut self, result: ItemResult) -> ServerEvent {
        let event_id = self.ids.event();
        match result {
            ItemResult::Completed {
                item_id,
                transcript,
                seconds,
            } => ServerEvent::transcription_completed(event_id, item_id, transcript, seconds),
            ItemResult::Failed { item_id, failure } => {
                let (ItemFailure::Precommit(cause) | ItemFailure::Transcription(cause)) = &failure;
                tracing::warn!(%item_id, %cause, "a live transcription item failed");
                match failure {
                    ItemFailure::Precommit(_) => ServerEvent::precommit_failed(event_id, item_id),
                    ItemFailure::Transcription(_) => {
                        ServerEvent::transcription_failed(event_id, item_id)
                    }
                }
            }
        }
    }

    /// Holds the results of the items whose completion has finished and
    /// gives their events.
    pub(in crate::speech::realtime) async fn finish_ready(
        &mut self,
    ) -> Result<Vec<ServerEvent>, SessionError> {
        let ready = self
            .committed
            .values()
            .filter(|item| item.finalization_finished())
            .map(|item| item.id().to_owned())
            .collect::<Vec<_>>();
        for item_id in ready {
            self.finish_finalization(&item_id).await?;
        }
        Ok(self.drain_events())
    }
}

/// `samples` at 16 kHz in whole milliseconds.
pub(in crate::speech::realtime) fn sample_millis(samples: u64) -> u64 {
    let millis = u128::from(samples) * 1_000 / EnginePolicy::SAMPLE_RATE as u128;
    u64::try_from(millis).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "events-tests.rs"]
mod tests;
