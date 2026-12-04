//! The `[local]` keys that decide how models load and unload (S-2.23):
//! `max_loaded_models` (S-10.11), `co_residency` (S-10.12),
//! `load_on_request` (S-10.2), `idle_unload_seconds` (S-10.15),
//! `idle_unload_save_slots` (S-10.18) and `idle_unload_requested_only`
//! (S-10.16), and `embedding_device` (S-15.37). They are read at start and again at each apply; the checks of
//! [`super::keys`] have refused every wrong value (a negative number, the
//! checks test `s2_4_s2_22_s2_23_every_problem_is_reported_in_one_message`, with
//! `max_loaded_models = -1`) before they are read.
//! (`pin_in_memory` is in [`super::Hold`], with `reserve_ram`.)

use serde::Deserialize;

/// `[local] co_residency` (S-10.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoResidency {
    /// `max_loaded_models` alone decides.
    Off,
    /// A load keeps the other models while graphics memory allows.
    Fit,
    /// A load keeps them or is refused.
    Always,
}

impl CoResidency {
    /// Its name as the settings file and `/admin/status` write it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Fit => "fit",
            Self::Always => "always",
        }
    }
}

/// `[local] embedding_device` (S-15.37): where the default embedding helper
/// runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmbeddingDevice {
    /// On a graphics card when one has room (decided when the helper is
    /// added).
    Auto,
    /// On the processor.
    Cpu,
    /// On the graphics card.
    Gpu,
}

impl EmbeddingDevice {
    /// Its name as the settings file and `GET /admin/embedding-model` write
    /// it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
        }
    }
}

/// The loading keys in effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Loading {
    /// `max_loaded_models`: 0 means no limit (default 1).
    pub(crate) max_loaded_models: usize,
    /// `co_residency` (default `off`).
    pub(crate) co_residency: CoResidency,
    /// `load_on_request` (default `false`).
    pub(crate) load_on_request: bool,
    /// `idle_unload_seconds`: 0 means never (default 0).
    pub(crate) idle_unload_seconds: u64,
    /// `idle_unload_save_slots` (default `true`).
    pub(crate) idle_unload_save_slots: bool,
    /// `idle_unload_requested_only` (default `false`).
    pub(crate) idle_unload_requested_only: bool,
    /// `embedding_device` (default `auto`).
    pub(crate) embedding_device: EmbeddingDevice,
}

impl Default for Loading {
    /// Every key left out.
    fn default() -> Self {
        Self {
            max_loaded_models: 1,
            co_residency: CoResidency::Off,
            load_on_request: false,
            idle_unload_seconds: 0,
            idle_unload_save_slots: true,
            idle_unload_requested_only: false,
            embedding_device: EmbeddingDevice::Auto,
        }
    }
}

/// The keys as written in `[local]`.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Written {
    max_loaded_models: Option<usize>,
    co_residency: Option<String>,
    load_on_request: Option<bool>,
    idle_unload_seconds: Option<u64>,
    idle_unload_save_slots: Option<bool>,
    idle_unload_requested_only: Option<bool>,
    embedding_device: Option<String>,
}

impl Written {
    /// The keys in effect: what is written, else the default.
    pub(super) fn read(&self) -> Loading {
        let default = Loading::default();
        let co_residency = match self.co_residency.as_deref() {
            Some("fit") => CoResidency::Fit,
            Some("always") => CoResidency::Always,
            _ => CoResidency::Off,
        };
        let embedding_device = match self.embedding_device.as_deref() {
            Some("cpu") => EmbeddingDevice::Cpu,
            Some("gpu") => EmbeddingDevice::Gpu,
            _ => EmbeddingDevice::Auto,
        };
        Loading {
            max_loaded_models: self.max_loaded_models.unwrap_or(default.max_loaded_models),
            co_residency,
            load_on_request: self.load_on_request.unwrap_or(default.load_on_request),
            idle_unload_seconds: self
                .idle_unload_seconds
                .unwrap_or(default.idle_unload_seconds),
            idle_unload_save_slots: self
                .idle_unload_save_slots
                .unwrap_or(default.idle_unload_save_slots),
            idle_unload_requested_only: self
                .idle_unload_requested_only
                .unwrap_or(default.idle_unload_requested_only),
            embedding_device,
        }
    }
}

#[cfg(test)]
#[path = "loading-tests.rs"]
mod tests;
