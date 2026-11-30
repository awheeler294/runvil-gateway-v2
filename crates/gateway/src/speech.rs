//! Live transcription (feature 32; SPEC section 23, COMPATIBILITY C-9).
//! Always built in (S-23.1). [`Speech`] is its state: the speech models
//! the profile chosen at start names (S-23.3), whether the speech load
//! runs or has finished (S-23.5), and whether the runtime runs on a
//! graphics card. It answers `speech` in `/admin/status` (S-23.6), the
//! live-transcription row of its `endpoints` list, and the speech models'
//! entries in `GET /v1/models` once ready (S-9.3).
//!
//! The live connection `GET /v1/realtime` signs up in [`routes`]. Once
//! serving, the speech load ([`load`]) gets the speech files ([`files`])
//! and starts the two speech workers ([`engine`]) on the binding to
//! whisper.cpp ([`whisper`]) through the whisper back end ([`backend`]),
//! and publishes the runtime ([`runtime`]). The sessions are not built
//! yet, so the route answers its bare refusals.

#[expect(dead_code, reason = "the sessions use the rest from milestone 20.10")]
mod admission;
#[expect(dead_code, reason = "used from milestone 20.10")]
mod audio;
#[expect(dead_code, reason = "the sessions use the rest from milestone 20.10")]
mod backend;
#[expect(dead_code, reason = "the sessions use the rest from milestone 20.10")]
mod engine;
mod files;
#[cfg_attr(not(test), expect(dead_code, reason = "used from milestone 20.10"))]
mod guidance;
pub(crate) mod load;
mod realtime;
mod routes;
#[expect(dead_code, reason = "the sessions use the rest from milestone 20.10")]
mod runtime;
#[expect(dead_code, reason = "used from milestone 20.10")]
mod segment;
mod stand_in;
#[expect(dead_code, reason = "used from milestone 20.10")]
mod take;
#[expect(dead_code, reason = "the sessions use the rest from milestone 20.10")]
mod whisper;

use std::sync::atomic::{AtomicBool, Ordering};

use schemars::JsonSchema;
use serde::Serialize;

/// Live transcription's state.
#[derive(Debug, Default)]
pub(crate) struct Speech {
    /// The speech models the profile chosen at start names, in its order.
    models: Vec<String>,
    /// Whether the speech load has finished (S-23.5).
    ready: AtomicBool,
    /// Whether the speech runtime in use runs on a graphics card.
    gpu: AtomicBool,
    /// Whether the speech load is running.
    loading: AtomicBool,
    /// Asked when the Gateway stops (S-1.24).
    stopping: crate::startup::stop::Stop,
    /// What the speech load needs; none when not set up.
    setup: Option<load::Setup>,
    /// The runtime the speech load publishes.
    runtime: runtime::Runtime,
}

/// `speech` in `/admin/status`, in the existing Gateway's shape (S-23.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "SpeechStatus")]
pub(crate) struct Report {
    /// Whether the profile chosen at start names a speech model.
    configured: bool,
    /// Whether the speech load has finished.
    ready: bool,
    /// Whether the speech runtime in use runs on a graphics card.
    gpu: bool,
}

impl Speech {
    /// Speech for the speech models `models` (none: not set up), with
    /// nothing to load.
    #[cfg(test)]
    pub(crate) fn new(models: Vec<String>) -> Self {
        Self {
            models,
            ..Self::default()
        }
    }

    /// Speech for the speech models `setup` names, to load once serving
    /// ([`Self::start`]).
    pub(crate) fn with_setup(setup: load::Setup) -> Self {
        Self {
            models: setup
                .models
                .iter()
                .map(|model| model.name.clone())
                .collect(),
            setup: (!setup.models.is_empty()).then_some(setup),
            ..Self::default()
        }
    }

    /// `speech` in `/admin/status` now (S-23.6).
    pub(crate) fn report(&self) -> Report {
        Report {
            configured: !self.models.is_empty(),
            ready: self.ready(),
            gpu: self.gpu.load(Ordering::Acquire),
        }
    }

    /// Whether the speech load has finished (S-23.5).
    pub(crate) fn ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    /// Whether the speech load is running (S-23.6's `provisioning`).
    pub(crate) fn loading(&self) -> bool {
        self.loading.load(Ordering::Acquire)
    }

    /// The speech models `GET /v1/models` lists now (S-9.1, S-9.3): the
    /// profile's, once the speech load has finished; none before.
    pub(crate) fn listed(&self) -> Vec<String> {
        if self.ready() {
            self.models.clone()
        } else {
            Vec::new()
        }
    }

    /// The speech load has finished, its runtime on a graphics card when
    /// `gpu`.
    pub(crate) fn finished(&self, gpu: bool) {
        self.gpu.store(gpu, Ordering::Release);
        self.loading.store(false, Ordering::Release);
        self.ready.store(true, Ordering::Release);
    }
}

#[cfg(test)]
#[path = "speech/status-tests.rs"]
mod status_tests;
