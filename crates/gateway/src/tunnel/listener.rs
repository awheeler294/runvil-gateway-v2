//! The public address's own listener (S-3.22): a loopback port used for
//! nothing else, which only `cloudflared` is told about. Requests through
//! it count as from another computer (`http::Listener::Public`): they
//! always need the key, the routes for this computer only refuse them, the
//! sign-in cookie is not accepted and only the public name is admitted in
//! `Host`. The main listener and the discovery file are unchanged.

use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::http::registry::TableError;
use crate::http::{self, Gate, Listener};

/// Serves `gate`'s routes on `bound` as the public address's listener, on
/// a task of its own, until the switch it gives is turned on or dropped;
/// open connections then finish as the main listener's do.
pub(crate) fn serve(
    gate: &Arc<Gate>,
    bound: TcpListener,
) -> Result<watch::Sender<bool>, TableError> {
    let app = http::router(Arc::clone(gate), Listener::Public)?;
    let (close, mut closing) = watch::channel(false);
    let closed = async move {
        let _ = closing.wait_for(|closed| *closed).await;
    };
    drop(tokio::spawn(crate::startup::connections::serve(
        bound, app, closed,
    )));
    Ok(close)
}
