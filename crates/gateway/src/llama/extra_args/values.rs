//! Step 5 of S-11.15: the values the Gateway itself reads from a checked
//! list, each at its last use (the one the model server takes): the
//! context, the layers on the graphics card, the share of each card
//! (S-12.12's messages) and the thinking budget (S-6.18's messages).

use super::Use;

/// The context's names.
const CONTEXT: [&str; 2] = ["-c", "--ctx-size"];

/// The layers' names.
const LAYERS: [&str; 3] = ["-ngl", "--gpu-layers", "--n-gpu-layers"];

/// The cards' shares' names.
const SPLIT: [&str; 2] = ["-ts", "--tensor-split"];

/// The thinking budget's name.
const BUDGET: [&str; 1] = ["--reasoning-budget"];

/// The first problem of the values in `uses`, in S-11.15's order.
pub(super) fn check(uses: &[Use<'_>]) -> Result<(), String> {
    if let Some(one) = last(uses, &CONTEXT) {
        context(one)?;
    }
    if let Some(one) = last(uses, &LAYERS) {
        layers(value(one))?;
    }
    if let Some(one) = last(uses, &SPLIT) {
        split(value(one))?;
    }
    if let Some(one) = last(uses, &BUDGET) {
        let budget = value(one).and_then(|text| text.parse::<i64>().ok());
        if let Some(problem) = crate::settings::budget_problem(budget) {
            return Err(problem);
        }
    }
    Ok(())
}

/// The last use in `uses` of an option named one of `names`.
fn last<'u, 'a>(uses: &'u [Use<'a>], names: &[&str]) -> Option<&'u Use<'a>> {
    uses.iter()
        .rev()
        .find(|one| names.contains(&one.name.as_str()))
}

/// The value of `one`, if it has one.
fn value<'a>(one: &Use<'a>) -> Option<&'a str> {
    one.values.first().copied()
}

/// `-c` or `--ctx-size`: a whole number from 0 up.
fn context(one: &Use<'_>) -> Result<(), String> {
    match value(one).and_then(|text| text.parse::<i64>().ok()) {
        None => Err(format!(
            "llama-server flag '{}' requires an integer value",
            one.name
        )),
        Some(..0) => Err(format!(
            "llama-server flag '{}' requires a non-negative integer value",
            one.name
        )),
        Some(_) => Ok(()),
    }
}

/// `-ngl`, `--gpu-layers` or `--n-gpu-layers`: `auto`, `all` or a whole
/// number from -1 up.
fn layers(value: Option<&str>) -> Result<(), String> {
    let start = "llama-server GPU layers flag requires an integer value";
    match value {
        Some("auto" | "all") => Ok(()),
        Some(text) => match text.parse::<i64>() {
            Ok(..-1) => Err(format!("{start} of at least -1")),
            Ok(_) => Ok(()),
            Err(_) => Err(format!("{start}, auto, or all")),
        },
        None => Err(format!("{start}, auto, or all")),
    }
}

/// `-ts` or `--tensor-split`: numbers separated by `,` or `/`, each finite
/// and from 0 up, with a positive total (S-12.12). A part that is not a
/// number gets S-12.12's message for a list that is not numbers.
fn split(value: Option<&str>) -> Result<(), String> {
    let shares: Option<Vec<f64>> = value.and_then(|text| {
        text.split([',', '/'])
            .map(|part| part.trim().parse::<f64>().ok())
            .collect()
    });
    let Some(shares) = shares else {
        return Err("`tensor_split` must be a list of numbers".to_owned());
    };
    if shares
        .iter()
        .any(|share| !share.is_finite() || *share < 0.0)
    {
        return Err("tensor_split entries must be finite and non-negative".to_owned());
    }
    if shares.iter().sum::<f64>() <= 0.0 {
        return Err("tensor_split must have a positive total".to_owned());
    }
    Ok(())
}
