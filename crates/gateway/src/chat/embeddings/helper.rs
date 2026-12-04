//! The default embedding helper on a request's path (S-15.37): added on
//! first need, with its device decided then (`[local] embedding_device`;
//! `auto` from the cards), and loaded whatever `[local] load_on_request`
//! says, since the Gateway adds it for the very request that needs it.
//! Requests arriving together all get the same helper, and a load already
//! running is joined (S-10.4).

use super::super::limits::Clock;
use super::super::on_request;
use crate::http::Gate;
use crate::http::error::ApiError;
use crate::llama::helper::auto_layers;
use crate::settings::EmbeddingDevice;

/// The helper's name, adding it first when there is none. The fixed layers
/// are those of the first request to add it (S-15.37).
pub(super) async fn name(gate: &Gate) -> String {
    if let Some(name) = gate.models.helper_name() {
        return name;
    }
    let layers = match gate.loads.loading().embedding_device {
        EmbeddingDevice::Cpu => 0,
        EmbeddingDevice::Gpu => -1,
        EmbeddingDevice::Auto => auto_layers(&gate.system.card_list().await),
    };
    gate.loads.add_helper(layers)
}

/// The helper `name` loaded, or the refusal of its load (S-10.28); the
/// wait counts against the first-word limit like any load a request waits
/// for (S-8.5).
pub(super) async fn loaded(gate: &Gate, name: &str) -> Result<(), ApiError> {
    if gate.models.is_ready(name) && !gate.models.has_died(name) {
        return Ok(());
    }
    let clock = Clock::start(gate.chat.limits(), tokio::time::Instant::now());
    on_request::wait(&gate.loads, &clock, name).await
}
