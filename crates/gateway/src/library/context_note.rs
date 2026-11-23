//! S-11.4's note on a model found on disk whose own context limit is below
//! what Workshop's chat needs. Split from [`super`] to keep each file
//! under 500 lines.

/// The context a downloaded model loads with, unless its own maximum is
/// smaller (PLAN-MVP2.md, the owner's answer to question 1, over S-11.4).
pub(crate) const FOUND_CONTEXT: u64 = 32_768;

/// S-11.4's note for a model found on disk whose own context limit,
/// `limit` tokens, is below the 32,768 Workshop's chat needs (C-5.3,
/// DECISIONS.md D-122), numbers written with thousands separators.
pub(crate) fn short_context_note(limit: u32) -> String {
    format!(
        "This model's own limit is {} tokens, below the {} that Workshop's chat needs, so \
         Workshop's chat may not accept it.",
        grouped(u64::from(limit)),
        grouped(FOUND_CONTEXT)
    )
}

/// `number` with a comma between each group of three digits.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
