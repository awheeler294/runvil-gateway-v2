//! The time limits of a start on the card for a load that may fall back
//! (S-13.36).

use std::time::Duration;

use crate::llama::server::Limits;

/// The outcome of the Vulkan reading (S-12.5, S-13.36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "S-12.5's reading is feature 13")
)]
pub(crate) enum Reading {
    /// At least one device found.
    Devices,
    /// It ran and found none.
    NoDevice,
    /// No answer within 15 seconds.
    Timeout,
    /// It died of a fault.
    Crashed,
    /// Any other failure.
    Error,
}

/// The reading while S-12.5 is not built: "other" (OVERNIGHT-DECISIONS.md
/// 166).
pub(crate) const NOT_READ: Reading = Reading::Error;

impl Reading {
    /// Whether the load is suspect after it (S-13.36).
    fn suspect(self) -> bool {
        matches!(self, Self::Timeout | Self::Crashed)
    }
}

/// A GiB.
const GIB: u128 = 1 << 30;

/// `seconds` for each GiB of `bytes`.
fn per_gib(seconds: u64, bytes: u64) -> Duration {
    let millis = u128::from(seconds) * 1000 * u128::from(bytes) / GIB;
    Duration::from_millis(u64::try_from(millis).unwrap_or(u64::MAX))
}

/// The limits of a start on the card (`first` for the load's first one)
/// after `reading`, with S-1.11's `limits` (W and T) and a model file of
/// `model_bytes` (S-13.36). After a suspect reading the first start's
/// window is the smaller of W and 300 s, later ones W, and the total the
/// larger of the window and 60 s per GiB; after any other outcome the
/// window is W and the total the larger of 3 × W and 180 s per GiB. The
/// total never exceeds T.
pub(crate) fn for_card(reading: Reading, first: bool, limits: Limits, model_bytes: u64) -> Limits {
    let (stall, total) = if reading.suspect() {
        let window = if first {
            limits.stall.min(Duration::from_secs(300))
        } else {
            limits.stall
        };
        (window, window.max(per_gib(60, model_bytes)))
    } else {
        let three = limits.stall.saturating_mul(3);
        (limits.stall, three.max(per_gib(180, model_bytes)))
    };
    Limits {
        stall,
        max: total.min(limits.max),
    }
}

#[cfg(test)]
#[path = "limits-tests.rs"]
mod tests;
