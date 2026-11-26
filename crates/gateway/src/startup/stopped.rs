//! Serving stopped on an error (S-1.28; S-1.1's errors; D-133, D-135).
//!
//! When the listener cannot be bound at start-up (S-1.1 step 5) or stops
//! later, a Gateway showing a tray stays in it: the status line reads
//! `Error - serving stopped`, a second disabled line right below it gives
//! the reason in one short plain line ([`reason`], such as `Port 52011 is
//! in use`, never a path or a key), Settings is greyed, and the full reason
//! with its causes goes to the log. It stays until Quit, or Ctrl+C or the
//! console closing, and then exits with a non-zero status ([`hold`]). A
//! Gateway without a tray (`--no-tray`, `--print-url`) logs the reason and
//! exits at once, non-zero.
//!
//! Not built yet (milestone 16.24): letting go of the instance lock and
//! `gateway.json` while it stays, and leaving when another Gateway starts.

use std::io;
use std::sync::Arc;

use super::cli::Launch;
use super::places::Places;
use super::registry::Registry;
use super::stop::Stop;
use super::tray::{self, LOOK_EVERY, Tray};
use super::{StartError, causes};
use crate::progress::Progress;

/// The tray's reason line for `error` (S-1.28): one short plain line,
/// naming no file path or key; the log has the full reason.
pub(crate) fn reason(error: &StartError) -> String {
    match error {
        StartError::Bind { address, source } => match source.kind() {
            io::ErrorKind::AddrInUse => format!("Port {} is in use", address.port()),
            io::ErrorKind::AddrNotAvailable => {
                format!("The address {} is not on this computer", address.ip())
            }
            io::ErrorKind::PermissionDenied => {
                format!("Port {} cannot be used: access denied", address.port())
            }
            _ => format!("Cannot listen on {address}"),
        },
        StartError::ServerEnded(_) => "The listener stopped unexpectedly".to_owned(),
        _ => "Serving stopped on an error".to_owned(),
    }
}

/// Serving stopped on `error` with `tray` shown: logs the full reason,
/// shows the status line and the reason line (and greys Settings), runs
/// the stop's `work` meanwhile, then keeps the icon until `asked` ends,
/// which is the owner choosing Quit, or Ctrl+C or the console closing
/// (D-135; the owner's answer B, OVERNIGHT-DECISIONS.md 116). No time limit
/// ends it, but an icon whose thread has ended (it could not be shown, so
/// no Quit can come) ends it at once.
pub(crate) async fn hold(
    tray: &Tray,
    error: &StartError,
    work: impl Future<Output = ()>,
    asked: impl Future<Output = ()>,
) {
    let reason = reason(error);
    tracing::error!(
        "{}; serving stopped, the tray shows it until Quit ({reason})",
        causes(error)
    );
    tray.feed().serving_stopped(reason);
    work.await;
    let gone = async {
        while !tray.icon_gone() {
            tokio::time::sleep(LOOK_EVERY).await;
        }
    };
    tokio::select! {
        () = asked => {}
        () = gone => tracing::warn!("the tray icon is gone, so no Quit can come: stopping"),
    }
}

/// S-1.1 step 5's listener could not be bound (`error`): with the tray, as
/// `launch` asks, it is shown with the error and the Gateway stays in it
/// ([`hold`]); the tray, once shown, is put in `shown`, for the exit to
/// remove. Without one, nothing waits. Either way `error` is given back,
/// so the process exits with a non-zero status. Nothing was served, so
/// there is no Settings page, model server or `gateway.json`.
pub(super) async fn bind_failed(
    error: StartError,
    launch: Launch,
    places: &Places,
    registry: Arc<dyn Registry>,
    shown: &mut Option<Tray>,
) -> Result<(), StartError> {
    if !tray::shows_tray(launch) {
        return Err(error);
    }
    let stop = Stop::new();
    let feed = tray::Feed::new(&Progress::new());
    let gateway = super::tray_gateway(&stop, String::new(), places, registry);
    if let Some(tray) = tray::show(launch, &feed, gateway) {
        hold(&tray, &error, async {}, super::stop_asked(&stop)).await;
        *shown = Some(tray);
    }
    Err(error)
}

#[cfg(test)]
#[path = "stopped-tests.rs"]
mod tests;
