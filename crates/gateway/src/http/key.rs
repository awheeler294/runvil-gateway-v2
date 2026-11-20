//! Reading and checking the key (C-10.1, C-10.3, S-3.1).
//!
//! The key is read from `Authorization: Bearer <key>` (the scheme in any
//! letter case, the value trimmed), or, when no `Authorization` header has
//! the `Bearer` scheme, from `x-api-key`. Any other `Authorization` scheme
//! counts as presenting a credential. The comparison is constant-time.

use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use subtle::ConstantTimeEq as _;

/// The header that can carry the key instead of `Authorization`.
pub(crate) const X_API_KEY: &str = "x-api-key";

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No key was presented.
    Missing,
    /// A key was presented and it is not the Gateway's.
    Wrong,
}

/// Checks the request's `headers` against `key`.
pub(crate) fn check(headers: &HeaderMap, key: &str) -> Result<(), Refusal> {
    let mut other_scheme = false;
    for value in headers.get_all(AUTHORIZATION) {
        let value = trim(value.as_bytes());
        let (scheme, rest) = match value.iter().position(|&byte| byte == b' ' || byte == b'\t') {
            Some(space) => (&value[..space], &value[space..]),
            None => (value, &[][..]),
        };
        if scheme.eq_ignore_ascii_case(b"bearer") {
            return compare(trim(rest), key);
        }
        other_scheme = true;
    }
    if let Some(value) = headers.get(X_API_KEY) {
        return compare(trim(value.as_bytes()), key);
    }
    if other_scheme {
        Err(Refusal::Wrong)
    } else {
        Err(Refusal::Missing)
    }
}

/// Compares a presented key with the Gateway's in constant time.
fn compare(presented: &[u8], key: &str) -> Result<(), Refusal> {
    if bool::from(presented.ct_eq(key.as_bytes())) {
        Ok(())
    } else {
        Err(Refusal::Wrong)
    }
}

/// `bytes` without surrounding spaces and tabs.
fn trim(bytes: &[u8]) -> &[u8] {
    let blank = |byte: &u8| *byte == b' ' || *byte == b'\t';
    let start = bytes
        .iter()
        .position(|byte| !blank(byte))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !blank(byte))
        .map_or(start, |last| last + 1);
    &bytes[start..end]
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};

    use super::{Refusal, check};

    const KEY: &str = "the-key";

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn s3_1_bearer_in_any_case_and_trimmed_is_accepted() {
        for value in [
            "Bearer the-key",
            "bearer the-key",
            "BEARER   the-key  ",
            " Bearer\tthe-key",
        ] {
            assert_eq!(
                check(&headers(&[("authorization", value)]), KEY),
                Ok(()),
                "{value}"
            );
        }
    }

    #[test]
    fn s3_1_x_api_key_is_read_when_no_bearer_header() {
        assert_eq!(check(&headers(&[("x-api-key", " the-key ")]), KEY), Ok(()));
        assert_eq!(
            check(
                &headers(&[("authorization", "Basic abc"), ("x-api-key", "the-key")]),
                KEY
            ),
            Ok(())
        );
        assert_eq!(
            check(
                &headers(&[("authorization", "Bearer wrong"), ("x-api-key", "the-key")]),
                KEY
            ),
            Err(Refusal::Wrong)
        );
    }

    #[test]
    fn s3_1_wrong_and_missing_keys_are_told_apart() {
        assert_eq!(check(&headers(&[]), KEY), Err(Refusal::Missing));
        for pairs in [
            &[("authorization", "Bearer wrong")][..],
            &[("authorization", "Bearer")][..],
            &[("authorization", "Bearer the-key2")][..],
            &[("authorization", "Basic the-key")][..],
            &[("authorization", "the-key")][..],
            &[("x-api-key", "")][..],
        ] {
            assert_eq!(
                check(&headers(pairs), KEY),
                Err(Refusal::Wrong),
                "{pairs:?}"
            );
        }
    }
}
