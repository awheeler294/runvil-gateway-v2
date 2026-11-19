//! Asking the Gateway to stop. Ctrl+C and `POST /shutdown` (C-3.7, S-1.26)
//! both ask here, so both run the same stop sequence (S-1.24); open event
//! streams watch it to end when the stop begins (C-7.4).

mod routes;

use std::sync::Arc;

use tokio::sync::watch;

/// Whether the stop has been asked for; clones share it.
#[derive(Debug, Clone)]
pub(crate) struct Stop(Arc<watch::Sender<bool>>);

impl Default for Stop {
    fn default() -> Self {
        Self::new()
    }
}

impl Stop {
    /// Not asked for yet.
    pub(crate) fn new() -> Self {
        Self(Arc::new(watch::Sender::new(false)))
    }

    /// Asks for the stop. Asking again changes nothing.
    pub(crate) fn request(&self) {
        self.0
            .send_if_modified(|stopping| !std::mem::replace(stopping, true));
    }

    /// A receiver whose value turns `true` when the stop is asked for.
    pub(crate) fn watch(&self) -> watch::Receiver<bool> {
        self.0.subscribe()
    }

    /// Waits until the stop is asked for.
    pub(crate) async fn requested(&self) {
        let mut stopping = self.watch();
        // The sender lives in `self`, so this ends only when asked.
        let _ = stopping.wait_for(|stopping| *stopping).await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Stop;

    #[tokio::test]
    async fn every_clone_hears_the_stop_once_asked() {
        let stop = Stop::new();
        let other = stop.clone();
        let waiting = tokio::time::timeout(Duration::from_millis(50), other.requested()).await;
        assert!(waiting.is_err(), "the stop was heard before it was asked");
        stop.request();
        stop.request();
        tokio::time::timeout(Duration::from_secs(5), other.requested())
            .await
            .unwrap();
        assert!(*other.watch().borrow());
    }
}
