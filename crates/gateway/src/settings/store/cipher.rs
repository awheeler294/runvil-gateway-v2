//! The encryption of saved keys (S-2.13): AES-256-GCM with a 12-byte
//! nonce, the setting's name bound in as additional authenticated data, so
//! a value moved to another setting's entry does not decrypt. The only file
//! that names the encryption library (`aws-lc-rs`; the owner's answer,
//! OVERNIGHT-DECISIONS.md 358).

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};

/// The nonce's length in bytes.
pub(crate) const NONCE_LEN: usize = 12;

/// The encryption key's length in bytes.
pub(crate) const KEY_LEN: usize = 32;

/// `plain` encrypted under `key` and `nonce` for the setting `setting`,
/// with its tag at the end; `None` when the library refuses (it does not
/// for these lengths).
pub(crate) fn seal(
    key: &[u8; KEY_LEN],
    nonce: [u8; NONCE_LEN],
    setting: &str,
    plain: &[u8],
) -> Option<Vec<u8>> {
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let mut sealed = plain.to_vec();
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(setting.as_bytes()),
        &mut sealed,
    )
    .ok()?;
    Some(sealed)
}

/// The plain bytes of `sealed` (as [`seal`] made it) for the setting
/// `setting`; `None` when it does not decrypt: another key, nonce or
/// setting, or changed bytes.
pub(crate) fn open(
    key: &[u8; KEY_LEN],
    nonce: [u8; NONCE_LEN],
    setting: &str,
    sealed: &[u8],
) -> Option<Vec<u8>> {
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let mut bytes = sealed.to_vec();
    let plain = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(setting.as_bytes()),
            &mut bytes,
        )
        .ok()?;
    Some(plain.to_vec())
}
