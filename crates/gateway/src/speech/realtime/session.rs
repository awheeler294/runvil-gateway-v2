//! One live session (S-23.7): the input being recorded, its interim passes
//! and the committed items still finishing. Ported from Vinnie's
//! `stt/api/src/realtime/session.rs` and `session/`: the state
//! ([`state`]), commits and items' results ([`items`]), and the server
//! events a session composes and its interim scheduling ([`events`]).
//!
//! An append runs in `spawn_blocking`: it decodes, resamples and
//! classifies the audio, and the first one opens the take's
//! voice-activity detector (which reads its model file), so a large
//! append never holds up the Gateway's one runtime thread.

use super::input::{InputSnapshot, UncommittedInput};
use super::item::CommittedItem;
use crate::speech::runtime::Lease;

mod events;
mod items;
mod state;

use state::{CANCELLED_PASS_CAPACITY, InterimEpoch, InterimTaskOutput};
pub(super) use state::{Session, SessionError};

/// Where an append goes: a new input opens with this id, settings and
/// runtime when none is open.
type Opening = Option<(String, InputSnapshot, Lease)>;

impl Session {
    /// Applies a `session.update` that was read whole (C-9.2).
    pub(super) fn update(&mut self, patch: super::wire::SessionPatch) {
        self.effective.apply(patch);
    }

    /// Applies the `session.update` `text`, for tests.
    #[cfg(test)]
    pub(super) fn update_text(&mut self, text: &str) -> Result<(), super::wire::ClientError> {
        let super::wire::ClientEvent::SessionUpdate { patch, .. } = super::wire::parse(text)?
        else {
            return Err(super::wire::ClientError::internal(None));
        };
        self.update(patch);
        Ok(())
    }

    /// Appends base64 PCM16 `payload` (C-9.2) off the runtime thread; the
    /// first append of an input opens it. A refused append changes
    /// nothing (S-23.10).
    pub(super) async fn append(&mut self, payload: String) -> Result<(), SessionError> {
        let (input, opening) = self.prepare_append()?;
        let appended =
            tokio::task::spawn_blocking(move || append_to(input, opening, &payload)).await;
        let (input, result) = appended.map_err(|_| SessionError::AppendTaskFailed)?;
        self.input = input;
        result
    }

    /// [`Self::append`] on this thread, for tests.
    #[cfg(test)]
    pub(super) fn append_base64(&mut self, payload: &str) -> Result<(), SessionError> {
        let (input, opening) = self.prepare_append()?;
        let (input, result) = append_to(input, opening, payload);
        self.input = input;
        result
    }

    /// Appends like [`Self::append_base64`], except that a take this
    /// append starts hears speech with `detector`.
    #[cfg(test)]
    pub(super) fn append_detecting(
        &mut self,
        payload: &str,
        detector: Box<dyn crate::speech::engine::SpeechDetector>,
    ) -> Result<(), SessionError> {
        if self.input.is_some() {
            return self.append_base64(payload);
        }
        let item_id = self.ids.item();
        let input = UncommittedInput::first_append_detecting(
            item_id,
            self.input_snapshot(),
            self.engine.clone(),
            payload,
            detector,
        )?;
        self.input = Some(input);
        Ok(())
    }

    /// The input to append to, or what opens one; an input whose accurate
    /// pass failed refuses more audio.
    fn prepare_append(&mut self) -> Result<(Option<UncommittedInput>, Opening), SessionError> {
        if let Some(failure) = self
            .input
            .as_ref()
            .and_then(UncommittedInput::pending_failure)
        {
            return Err(SessionError::PendingPrecommitFailure(failure));
        }
        if self.input.is_some() {
            return Ok((self.input.take(), None));
        }
        let opening = (self.ids.item(), self.input_snapshot(), self.engine.clone());
        Ok((None, Some(opening)))
    }

    fn input_snapshot(&self) -> InputSnapshot {
        InputSnapshot::new(
            self.effective.prompt().to_owned(),
            self.effective.hypothesis(),
        )
    }

    #[cfg(test)]
    pub(super) const fn input(&self) -> Option<&UncommittedInput> {
        self.input.as_ref()
    }

    /// Drops the input and its interim pass (`input_audio_buffer.clear`).
    pub(super) fn clear(&mut self) -> Result<(), SessionError> {
        if self.input.is_none() {
            return Ok(());
        }
        self.retire_interim()?;
        self.input = None;
        self.standard_interim_sent.clear();
        self.standard_interim_committed.clear();
        self.hypothesis_revision = 0;
        self.last_hypothesis = None;
        self.shown_finalized_seq = 0;
        self.hypothesis_window_end = 0;
        Ok(())
    }

    /// Cancels the interim pass in flight, kept to be waited for, and moves
    /// to a new epoch; refused when 8 cancelled passes are still unfinished.
    fn retire_interim(&mut self) -> Result<(), SessionError> {
        if self.interim_task.is_some() && self.canceled_tasks.len() == CANCELLED_PASS_CAPACITY {
            return Err(SessionError::CancelJoinAtCapacity);
        }
        self.invalidate_epoch();
        if let Some(task) = self.interim_task.take() {
            task.abort();
            self.canceled_tasks.push(task);
        }
        self.last_interim_end = None;
        Ok(())
    }

    pub(super) fn begin_interim(&mut self) -> Result<InterimEpoch, SessionError> {
        if self.input.is_none() {
            return Err(SessionError::NoInput);
        }
        let epoch = InterimEpoch(self.next_epoch);
        self.next_epoch = self.next_epoch.wrapping_add(1);
        self.current_epoch = Some(epoch);
        Ok(epoch)
    }

    /// Runs `task` as the interim pass, for tests.
    #[cfg(test)]
    pub(super) fn spawn_interim<F>(&mut self, task: F) -> Result<InterimEpoch, SessionError>
    where
        F: std::future::Future<Output = String> + Send + 'static,
    {
        if self.interim_task.is_some() && self.canceled_tasks.len() == CANCELLED_PASS_CAPACITY {
            return Err(SessionError::CancelJoinAtCapacity);
        }
        if let Some(previous) = self.interim_task.take() {
            previous.abort();
            self.canceled_tasks.push(previous);
        }
        let epoch = self.begin_interim()?;
        self.interim_task = Some(tokio::spawn(async move {
            InterimTaskOutput::Fixture(epoch, task.await)
        }));
        Ok(epoch)
    }

    /// A test's interim text as a delta, unless its epoch has passed.
    #[cfg(test)]
    pub(super) fn accept_interim(
        &mut self,
        epoch: InterimEpoch,
        transcript: String,
    ) -> Option<super::wire::ServerEvent> {
        if self.current_epoch != Some(epoch) {
            return None;
        }
        let item_id = self.input.as_ref()?.item_id().to_owned();
        Some(super::wire::ServerEvent::transcription_delta(
            self.ids.event(),
            item_id,
            transcript,
        ))
    }

    /// Awaits the interim pass in flight and gives its update.
    pub(super) async fn finish_interim(
        &mut self,
    ) -> Result<Option<super::wire::ServerEvent>, SessionError> {
        let Some(task) = self.interim_task.as_mut() else {
            return Ok(None);
        };
        let result = task.await;
        self.interim_task = None;
        match result.map_err(|_| SessionError::CanceledTaskFailed)? {
            #[cfg(test)]
            InterimTaskOutput::Fixture(epoch, transcript) => {
                Ok(self.accept_interim(epoch, transcript))
            }
            output @ InterimTaskOutput::Decode { .. } => self.accept_scheduled_interim(output),
        }
    }

    pub(super) fn interim_finished(&self) -> bool {
        self.interim_task
            .as_ref()
            .is_some_and(tokio::task::JoinHandle::is_finished)
    }

    #[cfg(test)]
    pub(super) const fn canceled_join_count(&self) -> usize {
        self.canceled_tasks.len()
    }

    /// Records a failed accurate pass before the commit, for tests.
    #[cfg(test)]
    pub(super) fn record_pending_failure(
        &mut self,
        failure: crate::speech::take::TakeFailure,
    ) -> Result<(), SessionError> {
        let input = self.input.as_mut().ok_or(SessionError::NoInput)?;
        input.record_pending_failure(failure);
        Ok(())
    }

    /// Waits for every cancelled interim pass, for tests.
    #[cfg(test)]
    pub(super) async fn join_canceled(&mut self) -> Result<(), SessionError> {
        while let Some(task) = self.canceled_tasks.first_mut() {
            let result = task.await;
            self.canceled_tasks.remove(0);
            self.record_canceled_result(&result);
        }
        self.take_canceled_failure()
    }

    /// Forgets the cancelled interim passes that have ended.
    pub(super) async fn reap_canceled(&mut self) -> Result<(), SessionError> {
        while let Some(task) = self
            .canceled_tasks
            .first_mut()
            .filter(|task| task.is_finished())
        {
            let result = task.await;
            self.canceled_tasks.remove(0);
            self.record_canceled_result(&result);
        }
        self.take_canceled_failure()
    }

    fn record_canceled_result(
        &mut self,
        result: &Result<InterimTaskOutput, tokio::task::JoinError>,
    ) {
        if result.as_ref().is_err_and(|error| !error.is_cancelled()) {
            self.canceled_task_failed = true;
        }
    }

    fn take_canceled_failure(&mut self) -> Result<(), SessionError> {
        if std::mem::take(&mut self.canceled_task_failed) {
            Err(SessionError::CanceledTaskFailed)
        } else {
            Ok(())
        }
    }

    fn invalidate_epoch(&mut self) {
        self.next_epoch = self.next_epoch.wrapping_add(1);
        self.current_epoch = None;
    }
}

/// Appends `payload` to `input`, or opens one as `opening` says; gives the
/// input back with the result.
fn append_to(
    input: Option<UncommittedInput>,
    opening: Opening,
    payload: &str,
) -> (Option<UncommittedInput>, Result<(), SessionError>) {
    match (input, opening) {
        (Some(mut input), _) => {
            let result = input.append_base64(payload).map_err(SessionError::from);
            (Some(input), result)
        }
        (None, Some((item_id, snapshot, engine))) => {
            match UncommittedInput::first_append(item_id, snapshot, engine, payload) {
                Ok(input) => (Some(input), Ok(())),
                Err(error) => (None, Err(error.into())),
            }
        }
        (None, None) => (None, Err(SessionError::NoInput)),
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut interim = Vec::with_capacity(self.canceled_tasks.len() + 1);
        interim.extend(self.interim_task.take());
        interim.append(&mut self.canceled_tasks);
        let finals = self
            .committed
            .values_mut()
            .filter_map(CommittedItem::take_finalization)
            .collect();
        if let Some(mut registration) = self.registration.take() {
            registration.retire(interim, finals);
        }
    }
}

#[cfg(test)]
#[path = "session/fixture.rs"]
pub(super) mod fixture;

#[cfg(test)]
#[path = "session-tests.rs"]
mod tests;

#[cfg(test)]
#[path = "session/forced-tests.rs"]
mod forced;
