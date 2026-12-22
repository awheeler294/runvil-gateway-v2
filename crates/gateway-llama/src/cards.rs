//! Graphics card choice rules: the checks and messages of S-12.11 to S-12.13
//! and the pure card-choice merge. The routes' JSON reading and the Gateway's
//! state changes live in the binary shell.

use gateway_platform::Card;
use std::collections::BTreeSet;

/// The message for a `gpus` value that is not a list of whole numbers.
pub const GPUS_SHAPE: &str = "`gpus` must be a list of whole numbers";

/// The message for a `tensor_split` value that is not a list of numbers.
pub const TENSOR_SPLIT_SHAPE: &str = "`tensor_split` must be a list of numbers";

/// Applies a given card choice over a base one (S-10.6, S-12.11): a given
/// `gpus` or `tensor_split` replaces the base value, and `gpus: []` with no
/// `tensor_split` clears the choice. A field not given keeps the base value.
#[must_use]
pub fn choice_over(
    base_gpus: &[i64],
    base_tensor_split: Option<&[f64]>,
    gpus: Option<&[i64]>,
    tensor_split: Option<&[f64]>,
) -> (Vec<i64>, Option<Vec<f64>>) {
    let clears = gpus.is_some_and(<[i64]>::is_empty);
    let gpus = gpus.unwrap_or(base_gpus).to_vec();
    let tensor_split = if let Some(shares) = tensor_split {
        Some(shares.to_vec())
    } else if clears {
        None
    } else {
        base_tensor_split.map(<[f64]>::to_vec)
    };
    (gpus, tensor_split)
}

/// S-12.12's checks on `gpus`: duplicates then negative numbers, as
/// messages without `{at}`.
#[must_use]
pub fn gpus_problem(gpus: &[i64]) -> Option<String> {
    let mut seen = BTreeSet::new();
    if gpus.iter().any(|number| !seen.insert(*number)) {
        return Some(format!(
            "Invalid gpus {gpus:?}: duplicate GPU IDs are not allowed."
        ));
    }
    let rejected: Vec<i64> = gpus.iter().copied().filter(|number| *number < 0).collect();
    if rejected.is_empty() {
        None
    } else {
        Some(format!(
            "Invalid gpus {gpus:?}: GPU IDs must be non-negative. Rejected IDs: {rejected:?}."
        ))
    }
}

/// S-12.12's checks on `tensor_split`: finite and non-negative entries, a
/// positive total.
#[must_use]
pub fn tensor_split_problem(shares: &[f64]) -> Option<String> {
    if shares
        .iter()
        .any(|share| !share.is_finite() || *share < 0.0)
    {
        return Some("tensor_split entries must be finite and non-negative".to_owned());
    }
    if shares.iter().sum::<f64>() <= 0.0 {
        return Some("tensor_split must have a positive total".to_owned());
    }
    None
}

/// S-12.12's check that `tensor_split` has one entry per chosen GPU.
#[must_use]
pub fn tensor_count_problem(gpus: &[i64], shares: usize) -> Option<String> {
    if gpus.is_empty() || shares == gpus.len() {
        None
    } else {
        Some(format!(
            "tensor_split must have one entry per GPU in gpus ({})",
            gpus.len()
        ))
    }
}

/// S-12.12's `tensor_split` checks on a card choice, which do not need the
/// cards.
#[must_use]
pub fn tensor_choice_problem(gpus: &[i64], tensor_split: Option<&[f64]>) -> Option<String> {
    tensor_split
        .and_then(tensor_split_problem)
        .or_else(|| tensor_split.and_then(|shares| tensor_count_problem(gpus, shares.len())))
}

/// S-12.13's checks against the freshly detected `cards` (`card.index`) and
/// the `backend` (S-12.1), with the Gateway's `CUDA_VISIBLE_DEVICES`. On
/// Vulkan builds only S-12.12's `gpus` checks apply.
#[must_use]
pub fn against_cards(
    gpus: &[i64],
    cards: &[Card],
    backend: &str,
    cuda_visible: Option<&str>,
) -> Option<String> {
    if backend == "vulkan" {
        return gpus_problem(gpus);
    }
    if matches!(backend, "cuda" | "rocm")
        && !gpus.is_empty()
        && let Some(value) = cuda_visible
        && !value.split(',').all(whole)
    {
        return Some(format!(
            "Invalid gpus {gpus:?}: explicit physical GPU IDs are unsupported when CUDA_VISIBLE_DEVICES uses non-numeric or subdevice entries (\"{value}\"). Omit gpus to use the parent-visible devices."
        ));
    }
    let indexes: Vec<u32> = cards.iter().map(|card| card.index).collect();
    if let Some(problem) = gpus_problem(gpus) {
        return Some(format!("{problem} Parent-visible GPUs: {indexes:?}"));
    }
    let allowed: Vec<u32> = if backend == "metal" { vec![0] } else { indexes };
    let outside: Vec<i64> = gpus
        .iter()
        .copied()
        .filter(|number| !allowed.iter().any(|index| i64::from(*index) == *number))
        .collect();
    if outside.is_empty() {
        None
    } else {
        Some(format!(
            "Invalid gpus {gpus:?}: requested GPUs {outside:?} are outside the parent-visible set {allowed:?}"
        ))
    }
}

/// Whether `text` is a whole number: one or more ASCII digits.
fn whole(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
#[path = "cards-tests.rs"]
mod tests;
