//! How a secret is shown in place of its value (S-2.12): its `hint`.

/// `value`'s hint (S-2.12): for a value longer than 10 characters its
/// first 3 characters, `…` and its last 4 (`sk-…6789`), otherwise `••••`;
/// `None` when there is no value.
pub(crate) fn hint(value: Option<&str>) -> Option<String> {
    let value = value.filter(|value| !value.is_empty())?;
    let chars: Vec<char> = value.chars().collect();
    if chars.len() > 10 {
        let first: String = chars.iter().take(3).collect();
        let last: String = chars.iter().skip(chars.len() - 4).collect();
        Some(format!("{first}\u{2026}{last}"))
    } else {
        Some("\u{2022}\u{2022}\u{2022}\u{2022}".to_owned())
    }
}

#[cfg(test)]
#[path = "secrets-tests.rs"]
mod tests;
