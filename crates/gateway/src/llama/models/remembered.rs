//! The load settings a load route call leaves behind (S-10.6, S-11.7):
//! kept per model in memory only, never written to `gateway.toml`, and
//! forgotten when the Gateway stops or an apply removes the model's entry
//! (S-10.27). They win over the entry's for every later load, by a call, a
//! request or the start-up profile ([`Models::in_effect`]). Overlapping
//! calls for one model are kept apart ([`Kept`]): a call that fails drops
//! only its own settings.

use std::sync::PoisonError;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Models, State};
use crate::settings::{GpuLayers, LocalModel, Written};

/// The load settings a call gave, other than `gpu_layers` (S-11.1's keys
/// marked "yes" that section 11 covers); `None` where the call set none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Given {
    /// `cache_type_k` (S-11.8).
    pub(crate) cache_type_k: Option<Written>,
    /// `cache_type_v` (S-11.8).
    pub(crate) cache_type_v: Option<Written>,
    /// `n_batch` (S-11.9).
    pub(crate) n_batch: Option<u32>,
    /// `n_ubatch` (S-11.9).
    pub(crate) n_ubatch: Option<u32>,
    /// `ctx_checkpoints` (S-11.9).
    pub(crate) ctx_checkpoints: Option<u32>,
    /// `cache_ram` (S-11.9).
    pub(crate) cache_ram: Option<i64>,
    /// `memory_mapping` (S-11.10).
    pub(crate) memory_mapping: Option<Written>,
    /// `chat_template`, never blank (S-11.18).
    pub(crate) chat_template: Option<Written>,
}

/// What a model keeps from the load route calls that succeeded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Remembered {
    /// The last call's GPU layers (S-11.7); `None` before any call.
    layers: Option<GpuLayers>,
    /// The other settings of the last call that gave any (S-10.6).
    given: Option<Given>,
}

impl Remembered {
    /// What is kept after a call deciding `layers` and giving `given`
    /// (`None` when it gave no setting but the layers) succeeds.
    pub(crate) fn after(&self, layers: GpuLayers, given: Option<Given>) -> Self {
        Self {
            layers: Some(layers),
            given: given.or_else(|| self.given.clone()),
        }
    }

    /// `model`, the entry, with these settings in place of its own.
    pub(crate) fn on(&self, model: LocalModel) -> LocalModel {
        let mut model = model;
        if let Some(layers) = self.layers {
            model.gpu_layers = layers;
        }
        let Some(given) = &self.given else {
            return model;
        };
        over(&mut model.cache_type_k, given.cache_type_k.as_ref());
        over(&mut model.cache_type_v, given.cache_type_v.as_ref());
        over(&mut model.n_batch, given.n_batch.as_ref());
        over(&mut model.n_ubatch, given.n_ubatch.as_ref());
        over(&mut model.ctx_checkpoints, given.ctx_checkpoints.as_ref());
        over(&mut model.cache_ram, given.cache_ram.as_ref());
        over(&mut model.memory_mapping, given.memory_mapping.as_ref());
        over(&mut model.chat_template, given.chat_template.as_ref());
        model
    }
}

/// `call`'s value in place of the entry's, where the call set one.
fn over<T: Clone>(entry: &mut Option<T>, call: Option<&T>) {
    if let Some(call) = call {
        *entry = Some(call.clone());
    }
}

/// What calls left behind for a model: the settings of the calls that
/// ended, and the calls still under way, in the order they began. A call
/// counts from the moment it begins (its load uses its settings), and is
/// dropped if it fails, so a failed call never undoes a later one's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The settings of every call that ended, in order.
    settled: Remembered,
    /// The calls under way, or that succeeded after one still under way.
    calls: Vec<Pending>,
}

/// A call under way.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    /// Its number, in the order calls began.
    number: u64,
    /// The layers it decides.
    layers: GpuLayers,
    /// The other settings it gives.
    given: Option<Given>,
    /// Whether it succeeded.
    succeeded: bool,
    /// Whether an unload ended it (S-10.9, the conductor's ruling).
    cancelled: bool,
}

impl Kept {
    /// The settings in effect for a load by the call `upto` (only the calls
    /// up to it count), or by anything else (`None`: every call).
    pub(super) fn upto(&self, upto: Option<u64>) -> Remembered {
        self.calls
            .iter()
            .filter(|call| !call.cancelled && upto.is_none_or(|upto| call.number <= upto))
            .fold(self.settled.clone(), |kept, call| {
                kept.after(call.layers, call.given.clone())
            })
    }
}

/// A load route call under way for one model ([`Models::called`]).
#[derive(Debug)]
pub(crate) struct Ticket {
    /// The states.
    models: Models,
    /// The model.
    name: String,
    /// The call's number.
    number: u64,
    /// Whether it has ended.
    ended: bool,
}

impl Ticket {
    /// The call's number, in the order calls began.
    pub(crate) fn number(&self) -> u64 {
        self.number
    }

    /// The call ended: kept if it `succeeded`, else dropped.
    pub(crate) fn end(mut self, succeeded: bool) {
        self.ended = true;
        self.models.ended(&self.name, self.number, succeeded);
    }
}

impl Drop for Ticket {
    /// A call that never ended (its load task broke off, say) ends as
    /// failed, so no later call waits on it for ever.
    fn drop(&mut self) {
        if !self.ended {
            self.ended = true;
            self.models.ended(&self.name, self.number, false);
        }
    }
}

impl Kept {
    /// An unload ends every call under way: each is answered as a
    /// cancelled load and its settings are dropped.
    pub(super) fn cancel_calls(&mut self) {
        self.calls
            .iter_mut()
            .filter(|call| !call.succeeded)
            .for_each(|call| call.cancelled = true);
    }
}

/// The number of the next call.
static NEXT: AtomicU64 = AtomicU64::new(1);

impl Models {
    /// `name`'s entry `model` with what calls left behind for it: the
    /// settings in effect (S-10.6).
    pub(crate) fn in_effect(&self, name: &str, model: LocalModel) -> LocalModel {
        self.in_effect_for(name, model, None)
    }

    /// [`Models::in_effect`] for a load by the call numbered `call`: the
    /// calls that began after it do not count.
    pub(crate) fn in_effect_for(
        &self,
        name: &str,
        model: LocalModel,
        call: Option<u64>,
    ) -> LocalModel {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let kept = entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.remembered.upto(call));
        drop(entries);
        match kept {
            Some(kept) => kept.on(model),
            None => model,
        }
    }

    /// A call deciding `layers` and giving `given` for `name` begins: its
    /// settings count from now; its ticket, which ends it.
    pub(crate) fn called(&self, name: &str, layers: GpuLayers, given: Option<Given>) -> Ticket {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        self.change(name, |entry| {
            entry.remembered.calls.push(Pending {
                number,
                layers,
                given,
                succeeded: false,
                cancelled: false,
            });
        });
        Ticket {
            models: self.clone(),
            name: name.to_owned(),
            number,
            ended: false,
        }
    }

    /// The call `number` for `name` ended: kept if it `succeeded`, else
    /// dropped, so the settings are those of the calls that succeeded,
    /// and of those still under way. Nothing for a call an apply removing
    /// the entry forgot (S-10.27).
    fn ended(&self, name: &str, number: u64, succeeded: bool) {
        self.change(name, |entry| {
            let kept = &mut entry.remembered;
            if succeeded {
                kept.calls
                    .iter_mut()
                    .filter(|call| call.number == number)
                    .for_each(|call| call.succeeded = true);
            } else {
                kept.calls.retain(|call| call.number != number);
            }
            while kept.calls.first().is_some_and(|call| call.succeeded) {
                let call = kept.calls.remove(0);
                kept.settled = kept.settled.after(call.layers, call.given);
            }
        });
    }

    /// Whether an unload ended the call `number` for `name`.
    pub(crate) fn call_cancelled(&self, name: &str, number: u64) -> bool {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.iter().any(|entry| {
            entry.name == name
                && entry
                    .remembered
                    .calls
                    .iter()
                    .any(|call| call.number == number && call.cancelled)
        })
    }

    /// [`Models::try_begin`] for a load the start-up profile began or not (`started_up`), for the call
    /// `number` (`None` for a load that is no call's), in one step: `None` when an unload ended the
    /// call, so it never begins a load after the unload.
    pub(crate) fn begin_for(
        &self,
        name: &str,
        state: State,
        number: Option<u64>,
        started_up: bool,
    ) -> Option<bool> {
        self.change(name, |entry| {
            let cancelled = number.is_some_and(|number| {
                entry
                    .remembered
                    .calls
                    .iter()
                    .any(|call| call.number == number && call.cancelled)
            });
            (!cancelled).then(|| super::usage::begin_entry(entry, state, started_up))
        })
    }

    /// Whether a call for `name` that began before the call `number` is
    /// still under way.
    pub(crate) fn earlier_call(&self, name: &str, number: u64) -> bool {
        let entries = self
            .0
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        entries.iter().any(|entry| {
            entry.name == name
                && entry
                    .remembered
                    .calls
                    .iter()
                    .any(|call| call.number < number && !call.succeeded)
        })
    }
}

#[cfg(test)]
#[path = "remembered-tests.rs"]
mod tests;
