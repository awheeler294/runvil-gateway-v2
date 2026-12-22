//! Graphics card choices: the checks of S-12.12 and S-12.13, and reading
//! the load route's `gpus` and `tensor_split` fields (S-12.11).

use gateway_platform::Card;
use serde_json::Map;
use serde_json::Value;
use std::collections::BTreeSet;

/// The message for a `gpus` value that is not a list of whole numbers.
pub(crate) const GPUS_SHAPE: &str = "`gpus` must be a list of whole numbers";

/// The message for a `tensor_split` value that is not a list of numbers.
pub(crate) const TENSOR_SPLIT_SHAPE: &str = "`tensor_split` must be a list of numbers";

/// The load or validate body's card fields as written.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RouteCards {
    /// `gpus`, when present and shaped as a list of whole numbers.
    pub(crate) gpus: Option<Vec<i64>>,
    /// `tensor_split`, when present and shaped as a list of numbers.
    pub(crate) tensor_split: Option<Vec<f64>>,
    /// Why `gpus` is not shaped as a list of whole numbers.
    pub(crate) gpus_shape_problem: Option<String>,
    /// Why `tensor_split` is not shaped as a list of numbers.
    pub(crate) tensor_shape_problem: Option<String>,
}

/// Reads the load or validate body's `gpus` and `tensor_split` fields;
/// `null` or left out is not given (S-12.11).
pub(crate) fn route_cards(object: &Map<String, Value>) -> RouteCards {
    let field = |key: &str| object.get(key).filter(|value| !value.is_null());
    let mut cards = RouteCards::default();
    match field("gpus") {
        None => {}
        Some(Value::Array(items)) => match items.iter().map(Value::as_i64).collect() {
            Some(numbers) => cards.gpus = Some(numbers),
            None => cards.gpus_shape_problem = Some(GPUS_SHAPE.to_owned()),
        },
        Some(_) => cards.gpus_shape_problem = Some(GPUS_SHAPE.to_owned()),
    }
    match field("tensor_split") {
        None => {}
        Some(Value::Array(items)) => {
            let numbers: Option<Vec<f64>> = items
                .iter()
                .map(|item| item.as_f64().filter(|number| number.is_finite()))
                .collect();
            match numbers {
                Some(numbers) => cards.tensor_split = Some(numbers),
                None => cards.tensor_shape_problem = Some(TENSOR_SPLIT_SHAPE.to_owned()),
            }
        }
        Some(_) => cards.tensor_shape_problem = Some(TENSOR_SPLIT_SHAPE.to_owned()),
    }
    cards
}

/// The card choice a validate route answers with: the body's fields over
/// `base`, where `gpus: []` and no `tensor_split` clears the choice
/// (S-12.11). `None` for a field the body did not shape properly.
pub(crate) fn merged_choice(
    base_gpus: &[i64],
    base_split: Option<&[f64]>,
    route: &RouteCards,
) -> (Option<Vec<i64>>, Option<Vec<f64>>) {
    let gpus = if route.gpus_shape_problem.is_some() {
        None
    } else {
        Some(route.gpus.clone().unwrap_or_else(|| base_gpus.to_vec()))
    };
    let split = if route.tensor_shape_problem.is_some() {
        None
    } else if let Some(shares) = &route.tensor_split {
        Some(shares.clone())
    } else if route.gpus.as_deref() == Some(&[]) {
        None
    } else {
        base_split.map(<[f64]>::to_vec)
    };
    (gpus, split)
}

/// S-12.12's checks on `gpus`: duplicates then negative numbers, as
/// messages without `{at}`.
pub(crate) fn gpus_problem(gpus: &[i64]) -> Option<String> {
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
pub(crate) fn tensor_split_problem(shares: &[f64]) -> Option<String> {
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
pub(crate) fn tensor_count_problem(gpus: &[i64], shares: usize) -> Option<String> {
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
pub(crate) fn tensor_choice_problem(gpus: &[i64], tensor_split: Option<&[f64]>) -> Option<String> {
    tensor_split
        .and_then(tensor_split_problem)
        .or_else(|| tensor_split.and_then(|shares| tensor_count_problem(gpus, shares.len())))
}

/// S-12.13's checks against the freshly detected `cards` (`card.index`) and
/// the `backend` (S-12.1), with the Gateway's `CUDA_VISIBLE_DEVICES`. On
/// Vulkan builds only S-12.12's `gpus` checks apply.
pub(crate) fn against_cards(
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
