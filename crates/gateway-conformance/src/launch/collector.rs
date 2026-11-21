//! A process's output, read on its own thread.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use super::POLL;

/// Output read on its own thread, so a full pipe never blocks the process
/// and waiting never depends on the pipe being closed.
#[derive(Debug, Clone, Default)]
pub(super) struct Collector {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: Arc<AtomicBool>,
}

impl Collector {
    pub(super) fn start(stream: Option<impl Read + Send + 'static>) -> Self {
        let collector = Self::default();
        let Some(mut stream) = stream else {
            collector.done.store(true, Ordering::Release);
            return collector;
        };
        let shared = collector.clone();
        thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(read) = stream.read(&mut chunk) {
                if read == 0 {
                    break;
                }
                lock(&shared.bytes).extend_from_slice(&chunk[..read]);
            }
            shared.done.store(true, Ordering::Release);
        });
        collector
    }

    /// What was read, waiting until `deadline` at most for the stream to
    /// end.
    pub(super) fn text(&self, deadline: Instant) -> String {
        while !self.done.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(POLL);
        }
        String::from_utf8_lossy(&lock(&self.bytes)).into_owned()
    }

    /// What was read so far, without waiting.
    pub(super) fn so_far(&self) -> String {
        String::from_utf8_lossy(&lock(&self.bytes)).into_owned()
    }
}

/// Locks `bytes`, also after a reader thread panicked.
fn lock(bytes: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    bytes.lock().unwrap_or_else(PoisonError::into_inner)
}
