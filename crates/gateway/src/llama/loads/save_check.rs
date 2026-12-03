//! Whether a model's conversations may be saved before an idle unload
//! (S-10.18's skip rules) and the size and disk checks (S-10.21).
//!
//! S-10.21 asks for S-12's estimate, which comes with feature 13. Until
//! then [`estimate`] is the size of the conversation memory worked out
//! from the model file's header alone: layers, cache width, context and
//! memory formats. Flash attention, the micro-batch size and a shared pool
//! of slots add nothing to it (proposed decision, 24.6); a header that does
//! not give what it needs makes the estimate unknown, which the checks
//! treat as S-10.21 says.

use std::ffi::OsString;

use crate::library::gguf::Header;

/// 1 GiB.
pub(super) const GIB: u64 = 1_073_741_824;

/// The limit when nothing else is set: 10 GiB (S-10.21).
const DEFAULT_LIMIT: u64 = 10 * GIB;

/// The limit: `RUNVIL_SLOT_SAVE_MAX_BYTES` when it is a positive whole
/// number (`environment` is its value), else 10 GiB (S-10.21).
pub(super) fn limit(environment: Option<&str>) -> u64 {
    environment
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|bytes| *bytes > 0)
        .unwrap_or(DEFAULT_LIMIT)
}

/// Why nothing is saved for a model server started with `args` and a model
/// file with `header` (S-10.18), or `None` when it may be.
pub(super) fn not_saved(args: &[OsString], header: Option<&Header>) -> Option<&'static str> {
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    if !has("--slot-save-path") {
        return Some("its model server was started without a save folder");
    }
    // The last of the two flags decides.
    let cache = args
        .iter()
        .rev()
        .find(|arg| *arg == "--cache-prompt" || *arg == "--no-cache-prompt");
    if cache.is_some_and(|arg| arg == "--no-cache-prompt") {
        return Some("its prompt cache is off");
    }
    if header.is_some_and(|header| header.sliding_window.is_some()) && !has("--swa-full") {
        return Some("its model has a sliding window and --swa-full is not on");
    }
    None
}

/// The value after the option `names` in `args`.
fn after<'a>(args: &'a [OsString], names: &[&str]) -> Option<&'a str> {
    let at = args
        .iter()
        .rposition(|arg| names.iter().any(|name| arg == name))?;
    args.get(at + 1)?.to_str()
}

/// Bytes for 32 numbers of the cache format `name`; f16 when it is not
/// known.
fn per_32(name: Option<&str>) -> u128 {
    match name {
        Some("f32") => 128,
        Some("q8_0") => 34,
        Some("q5_1") => 24,
        Some("q5_0") => 22,
        Some("q4_1") => 20,
        Some("q4_0" | "iq4_nl") => 18,
        _ => 64,
    }
}

/// The size of the model's conversation memory in bytes, from its header,
/// for the context its model server was started with (`-c`, else
/// `reported`) and its memory formats; `None` when the header or the
/// context does not give it.
pub(super) fn estimate(header: &Header, args: &[OsString], reported: Option<u32>) -> Option<u64> {
    let context = match after(args, &["-c", "--ctx-size"]) {
        Some(text) => text.parse::<u64>().ok()?,
        None => u64::from(reported?),
    };
    let heads = header.head_count.filter(|heads| *heads > 0)?;
    let cache_heads = header.head_count_kv.unwrap_or(heads);
    let width = u128::from(header.embedding_length?) / u128::from(heads) * u128::from(cache_heads);
    let formats = per_32(after(args, &["-ctk", "--cache-type-k"]))
        + per_32(after(args, &["-ctv", "--cache-type-v"]));
    let bytes = u128::from(context) * u128::from(header.block_count?) * width * formats / 32;
    if context == 0 || bytes == 0 {
        return None;
    }
    Some(u64::try_from(bytes).unwrap_or(u64::MAX))
}

/// S-10.21's checks: nothing is saved when `estimate` is above `limit`, or
/// when the drive has `free` bytes, less than the estimate plus 1 GiB (the
/// limit plus 1 GiB when the estimate is unknown); free space that cannot
/// be read lets the save go ahead. The reason, for the log.
pub(super) fn allowed(estimate: Option<u64>, limit: u64, free: Option<u64>) -> Result<(), String> {
    if let Some(estimate) = estimate
        && estimate > limit
    {
        return Err(format!(
            "the estimate of {estimate} bytes is above the limit of {limit}"
        ));
    }
    let needed = estimate.unwrap_or(limit).saturating_add(GIB);
    match free {
        Some(free) if free < needed => Err(format!(
            "the drive has {free} bytes free and {needed} are needed"
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "save_check-tests.rs"]
mod tests;
