//! Graphics card choices on the Gateway side: reading the load and validate
//! routes' `gpus` and `tensor_split` fields (S-12.11), applying them over a
//! model's choice, and checking a choice against freshly detected cards. The
//! pure card rules and their messages are re-exported from [`gateway_llama`].

pub(crate) use gateway_llama::{
    GPUS_SHAPE, TENSOR_SPLIT_SHAPE, against_cards, choice_over, gpus_problem,
    tensor_choice_problem, tensor_count_problem, tensor_split_problem,
};
use gateway_platform::Card;
use serde_json::Map;
use serde_json::Value;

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

/// S-12.12's shape problems with `route`'s card fields, in field order.
pub(crate) fn shape_problems(route: &RouteCards) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(problem) = &route.gpus_shape_problem {
        problems.push(problem.clone());
    }
    if let Some(problem) = &route.tensor_shape_problem {
        problems.push(problem.clone());
    }
    problems
}

/// The card choice a validate route answers with: the body's fields over
/// `base`, where `gpus: []` and no `tensor_split` clears the choice
/// (S-12.11). `None` for a field the body did not shape properly.
pub(crate) fn merged_choice(
    base_gpus: &[i64],
    base_split: Option<&[f64]>,
    route: &RouteCards,
) -> (Option<Vec<i64>>, Option<Vec<f64>>) {
    let (gpus, split) = choice_over(
        base_gpus,
        base_split,
        route.gpus.as_deref(),
        route.tensor_split.as_deref(),
    );
    (
        route.gpus_shape_problem.is_none().then_some(gpus),
        route
            .tensor_shape_problem
            .is_none()
            .then_some(split)
            .flatten(),
    )
}

/// The freshly detected build and cards of the model server program.
pub(crate) type Detected = (&'static str, Vec<Card>);

/// Whether a model's card choice asks for fresh card detection (S-12.13):
/// any chosen `gpus` or a `tensor_split`.
pub(crate) fn chooses_cards(gpus: &[i64], tensor_split: Option<&[f64]>) -> bool {
    !gpus.is_empty() || tensor_split.is_some()
}

/// The Gateway's own `CUDA_VISIBLE_DEVICES`, for S-12.13 rule 1.
fn cuda_visible() -> Option<String> {
    std::env::var_os("CUDA_VISIBLE_DEVICES").map(|value| value.to_string_lossy().into_owned())
}

/// S-12.13's checks on `gpus` against freshly detected cards, with the
/// Gateway's `CUDA_VISIBLE_DEVICES`; returns the detected cards on success.
pub(crate) fn check_against_cards(gpus: &[i64], detected: Detected) -> Result<Vec<Card>, String> {
    let (backend, cards) = detected;
    match against_cards(gpus, &cards, backend, cuda_visible().as_deref()) {
        Some(problem) => Err(problem),
        None => Ok(cards),
    }
}

#[cfg(test)]
#[path = "cards-tests.rs"]
mod tests;
