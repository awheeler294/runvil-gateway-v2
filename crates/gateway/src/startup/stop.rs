//! Asking the Gateway to stop. Ctrl+C, closing the console window
//! ([`from_console`]), `POST /shutdown` (C-3.7) and the tray's Quit (C-3.9,
//! S-1.26) all ask here, so
//! all run the same stop sequence (S-1.24); open event streams watch it to
//! end when the stop begins (C-7.4).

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

/// Waits until the console asks the Gateway to stop: Ctrl+C (S-1.24,
/// C-3.6) or, on Windows, its console window being closed (ROADMAP-MENU.md
/// feature 6; OVERNIGHT-DECISIONS.md 107). Windows ends a process a few
/// seconds after its window closes, so the stop sequence may be cut short
/// there. A signal that cannot be listened for is logged and never comes.
pub(crate) async fn from_console() {
    tokio::select! {
        () = ctrl_c() => tracing::info!("Ctrl+C asked the Gateway to stop"),
        () = window_closed() => tracing::info!("closing the console window asked the Gateway to stop"),
    }
}

/// Waits for Ctrl+C.
async fn ctrl_c() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::warn!("cannot listen for Ctrl+C: {error}");
        std::future::pending::<()>().await;
    }
}

/// Waits for the console window to be closed (Windows only).
async fn window_closed() {
    #[cfg(windows)]
    match tokio::signal::windows::ctrl_close() {
        Ok(mut closed) => {
            closed.recv().await;
            return;
        }
        Err(error) => tracing::warn!("cannot listen for the console window closing: {error}"),
    }
    std::future::pending::<()>().await;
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
