//! The large-download confirmation (S-13.10): a build whose download, with
//! NVIDIA's libraries file (S-13.17), is over 1,000,000,000 bytes is not
//! downloaded unless the install is confirmed (`--confirm-large`; the
//! routes' `confirm_large`). The refusal names the one to use
//! (OVERNIGHT-DECISIONS.md 183). The automatic first install is never
//! checked (S-13.41).

use super::pick::Picked;

/// The largest download allowed without a confirmation, in bytes.
pub(crate) const LIMIT: u64 = 1_000_000_000;

/// The install command's confirmation (S-1.6).
pub(crate) const COMMAND_OPTION: &str = "--confirm-large";

/// The bytes `picked` downloads: the build file and NVIDIA's libraries
/// file, as GitHub lists them.
pub(crate) fn download_bytes(picked: &Picked<'_>) -> u64 {
    picked
        .build
        .size
        .saturating_add(picked.runtime.map_or(0, |runtime| runtime.size))
}

/// S-13.10's check: `Ok` when `picked` is within the limit or `confirmed`;
/// the refusal names the confirmation `confirm_with`.
pub(crate) fn check(
    picked: &Picked<'_>,
    confirmed: bool,
    confirm_with: &str,
) -> Result<(), String> {
    let bytes = download_bytes(picked);
    if bytes > LIMIT && !confirmed {
        Err(too_large(picked.backend, bytes, confirm_with))
    } else {
        Ok(())
    }
}

/// S-13.10's refusal for a `backend` build of `bytes`, naming the
/// confirmation `confirm_with` (S-13.10's `confirm_large` on the routes).
pub(crate) fn too_large(backend: &str, bytes: u64, confirm_with: &str) -> String {
    format!(
        "the {backend} build is {} GB, over the 1 GB limit; ask again with {confirm_with} to download it",
        gigabytes(bytes)
    )
}

/// Whether `reason` is S-13.10's refusal naming the confirmation
/// `confirm_with`.
pub(crate) fn is_too_large(reason: &str, confirm_with: &str) -> bool {
    reason.starts_with("the ")
        && reason.ends_with(&format!(
            " GB, over the 1 GB limit; ask again with {confirm_with} to download it"
        ))
}

/// Bytes as decimal gigabytes with one decimal, for people.
fn gigabytes(bytes: u64) -> String {
    let tenths = bytes.saturating_add(50_000_000) / 100_000_000;
    format!("{}.{}", tenths / 10, tenths % 10)
}

#[cfg(test)]
#[path = "size-tests.rs"]
mod tests;
