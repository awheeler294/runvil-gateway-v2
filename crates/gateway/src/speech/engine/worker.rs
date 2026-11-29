//! One speech worker: a thread that owns its decoder and a queue of up to
//! 8 waiting passes.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use super::{DecodeMode, DecodeOutput, DecodeRequest, Decoder, ModelFactory, TranscribeError};

/// The passes that may wait for each worker (S-23.7's limits).
pub(crate) const JOB_CAPACITY: usize = 8;

type DecodeResult = Result<DecodeOutput, TranscribeError>;

/// What a worker reports once its decoder is made: whether it has one.
pub(crate) type Started = mpsc::Receiver<Result<bool, TranscribeError>>;

struct Job {
    request: DecodeRequest,
    reply: tokio::sync::oneshot::Sender<DecodeResult>,
    lifetime_guard: Option<Arc<dyn Send + Sync>>,
}

/// The handle to one worker thread.
#[derive(Debug)]
pub(crate) struct Transcriber {
    state: Mutex<TranscriberState>,
    stopping: Arc<AtomicBool>,
}

#[derive(Debug)]
struct TranscriberState {
    job_tx: Option<mpsc::SyncSender<Job>>,
    worker: Option<std::thread::JoinHandle<()>>,
    join_panicked: bool,
}

impl Transcriber {
    /// Starts the worker `name`, which makes its decoder for `mode` and
    /// reports on the returned receiver.
    pub(crate) fn spawn(
        name: &'static str,
        factory: Arc<dyn ModelFactory>,
        mode: DecodeMode,
    ) -> Result<(Self, Started), TranscribeError> {
        let (job_tx, job_rx) = mpsc::sync_channel::<Job>(JOB_CAPACITY);
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let stopping = Arc::new(AtomicBool::new(false));
        let worker_stopping = Arc::clone(&stopping);
        let worker = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                worker_loop(
                    factory.as_ref(),
                    mode,
                    &job_rx,
                    &started_tx,
                    &worker_stopping,
                );
            })
            .map_err(TranscribeError::SpawnWorker)?;
        let state = TranscriberState {
            job_tx: Some(job_tx),
            worker: Some(worker),
            join_panicked: false,
        };
        Ok((
            Self {
                state: Mutex::new(state),
                stopping,
            },
            started_rx,
        ))
    }

    /// Queues `request` without waiting; its answer comes on the receiver.
    fn submit(
        &self,
        mut request: DecodeRequest,
    ) -> Result<tokio::sync::oneshot::Receiver<DecodeResult>, TranscribeError> {
        let (reply, reply_rx) = tokio::sync::oneshot::channel();
        let lifetime_guard = request.take_lifetime_guard();
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(job_tx) = &state.job_tx else {
            return Err(TranscribeError::WorkerGone);
        };
        let job = Job {
            request,
            reply,
            lifetime_guard,
        };
        job_tx.try_send(job).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => TranscribeError::Overloaded,
            mpsc::TrySendError::Disconnected(_) => TranscribeError::WorkerGone,
        })?;
        Ok(reply_rx)
    }

    /// Runs one pass on this worker. Dropping the future gives up the
    /// answer; a waiting pass is then skipped, a running one finishes.
    pub(crate) async fn transcribe(&self, request: DecodeRequest) -> DecodeResult {
        let reply_rx = self.submit(request)?;
        reply_rx.await.map_err(|_| TranscribeError::WorkerGone)?
    }

    /// Closes the queue and joins the thread, waiting for a running pass
    /// (decoding cannot be interrupted). Blocks its thread; calling it again
    /// changes nothing.
    pub(crate) fn shutdown(&self) -> Result<(), TranscribeError> {
        self.stopping.store(true, Ordering::Release);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        drop(state.job_tx.take());
        if let Some(worker) = state.worker.take() {
            state.join_panicked = worker.join().is_err();
        }
        if state.join_panicked {
            Err(TranscribeError::ShutdownPanicked)
        } else {
            Ok(())
        }
    }

    /// Tells the worker to stop and lets its thread go without waiting: it
    /// holds only its own things, so it finishes a running pass (or a model
    /// still loading) on its own and ends.
    fn signal_and_detach(&self) {
        self.stopping.store(true, Ordering::Release);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        drop(state.job_tx.take());
        drop(state.worker.take());
    }
}

impl Drop for Transcriber {
    fn drop(&mut self) {
        // Drop can neither wait nor report: `shutdown` is the joining path.
        self.signal_and_detach();
    }
}

fn worker_loop(
    factory: &dyn ModelFactory,
    mode: DecodeMode,
    job_rx: &mpsc::Receiver<Job>,
    started_tx: &mpsc::SyncSender<Result<bool, TranscribeError>>,
    stopping: &AtomicBool,
) {
    let created = catch_unwind(AssertUnwindSafe(|| factory.create(mode)))
        .unwrap_or(Err(TranscribeError::WorkerPanicked));
    let mut decoder: Box<dyn Decoder> = match created {
        Ok(decoder) => {
            if started_tx.send(Ok(decoder.is_some())).is_err() {
                return;
            }
            let Some(decoder) = decoder else {
                return;
            };
            decoder
        }
        Err(error) => {
            // Nobody may be waiting any more (the start-up limit passed).
            drop(started_tx.send(Err(error)));
            return;
        }
    };
    while !stopping.load(Ordering::Acquire) {
        let Ok(job) = job_rx.recv() else {
            return;
        };
        if stopping.load(Ordering::Acquire) {
            return;
        }
        if job.reply.is_closed() {
            continue;
        }
        let result = catch_unwind(AssertUnwindSafe(|| decoder.decode(job.request)));
        drop(job.lifetime_guard);
        if let Ok(result) = result {
            if !stopping.load(Ordering::Acquire) {
                // A caller that left no longer needs the answer.
                drop(job.reply.send(result));
            }
        } else {
            // A panicked decoder is not used again: the worker ends.
            drop(job.reply.send(Err(TranscribeError::WorkerPanicked)));
            return;
        }
    }
}

#[cfg(test)]
#[path = "worker-tests.rs"]
mod tests;
