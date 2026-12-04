//! The default embedding helper on a request's path (S-15.37): added on
//! first need, with its device decided then (`[local] embedding_device`;
//! `auto` from the cards), and loaded whatever `[local] load_on_request`
//! says, since the Gateway adds it for the very request that needs it.
//! Requests arriving together all get the same helper, and a load already
//! running is joined (S-10.4).

use axum::http::StatusCode;

use super::super::limits::Clock;
use super::super::on_request;
use crate::http::Gate;
use crate::http::error::{ApiError, ErrorType};
use crate::llama::helper::auto_layers;
use crate::settings::EmbeddingDevice;

/// The helper's name, adding it first when there is none. The fixed layers
/// are those of the first request to add it (S-15.37).
pub(super) async fn name(gate: &Gate, clock: &Clock) -> Result<String, ApiError> {
    // A helper an apply just replaced is still going: the new one is
    // added once it has gone (S-15.37).
    // It waits within the request's first-word limit (S-8.5).
    let gone = async {
        let mut changes = gate.models.changes();
        loop {
            changes.borrow_and_update();
            if !gate.models.is_replaced(&gate.loads.embedding_names().name)
                || changes.changed().await.is_err()
            {
                break;
            }
        }
    };
    match clock.first_by() {
        Some(by) => tokio::time::timeout_at(by, gone)
            .await
            .map_err(|_| clock.late_headers())?,
        None => gone.await,
    }
    if let Some(name) = gate.models.helper_name() {
        return Ok(name);
    }
    let layers = match gate.loads.loading().embedding_device {
        EmbeddingDevice::Cpu => 0,
        EmbeddingDevice::Gpu => -1,
        EmbeddingDevice::Auto => auto_layers(&gate.system.card_list().await),
    };
    Ok(gate.loads.add_helper(layers))
}

/// The helper `name` loaded, or the refusal of its load (S-10.28); the
/// wait counts against the first-word limit like any load a request waits
/// for (S-8.5).
pub(super) async fn loaded(gate: &Gate, clock: &Clock, name: &str) -> Result<(), ApiError> {
    if gate.models.is_ready(name) && !gate.models.has_died(name) {
        return Ok(());
    }
    // A request still holding a helper a setting change just replaced
    // would have to start it again (S-10.13).
    if gate.models.is_replaced(name) {
        return Err(replaced(name));
    }
    let waited = on_request::wait(&gate.loads, clock, name).await;
    if waited.is_err() && gate.models.is_replaced(name) {
        return Err(replaced(name));
    }
    waited
}

/// S-10.13's refusal of a request holding a helper that was replaced.
fn replaced(name: &str) -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorType::Server,
        "model_busy",
        format!("`{name}` was just removed or replaced; try again"),
    )
}
