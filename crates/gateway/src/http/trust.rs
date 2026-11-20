//! Loopback trust (C-10.2, S-3.2): when a program on this computer may come
//! without a key, and what `Sec-Fetch-Site` says about a request (which the
//! sign-in cookie needs too, S-3.3).
//!
//! The MVP has no `[server] trust_loopback` setting yet: trust is on, its
//! default.

use axum::http::HeaderMap;
use axum::http::header::{HOST, ORIGIN};

use super::error::ApiError;

/// The browser's fetch metadata header.
const SEC_FETCH_SITE: &str = "sec-fetch-site";

/// What a request's `Sec-Fetch-Site` header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FetchSite {
    /// There is none: not a browser, or an old one.
    Absent,
    /// Every one is `same-origin` or `none` (letter case ignored).
    SameOriginOrNone,
    /// Another value, such as `same-site` or `cross-site`.
    Other,
}

/// What `headers` say in `Sec-Fetch-Site`.
pub(crate) fn fetch_site(headers: &HeaderMap) -> FetchSite {
    let mut values = headers.get_all(SEC_FETCH_SITE).iter().peekable();
    if values.peek().is_none() {
        return FetchSite::Absent;
    }
    let acceptable = values.all(|value| {
        let value = value.as_bytes().trim_ascii();
        value.eq_ignore_ascii_case(b"same-origin") || value.eq_ignore_ascii_case(b"none")
    });
    if acceptable {
        FetchSite::SameOriginOrNone
    } else {
        FetchSite::Other
    }
}

/// Whether a request from this computer that presents no key and no
/// sign-in cookie is let in without one (C-10.2, S-3.2): its
/// `Sec-Fetch-Site` is absent, `same-origin` or `none`, and its `Origin`,
/// when present, is `http://` or `https://` followed by exactly its `Host`.
/// Else the refusal, with S-3.2's message.
pub(crate) fn keyless(headers: &HeaderMap) -> Result<(), ApiError> {
    if fetch_site(headers) == FetchSite::Other {
        return Err(ApiError::keyless_refused(
            "An API key is required: cross-site browser requests need a key.",
        ));
    }
    let mut origins = headers.get_all(ORIGIN).iter().peekable();
    if origins.peek().is_some() {
        let host = headers.get(HOST).map(|host| host.as_bytes().trim_ascii());
        let matches = |origin: &[u8]| {
            let origin = origin.trim_ascii();
            let rest = strip_prefix_ignoring_case(origin, b"http://")
                .or_else(|| strip_prefix_ignoring_case(origin, b"https://"));
            matches!((rest, host), (Some(rest), Some(host)) if rest.eq_ignore_ascii_case(host))
        };
        if !origins.all(|origin| matches(origin.as_bytes())) {
            return Err(ApiError::keyless_refused(
                "An API key is required: browser requests from other sites need a key.",
            ));
        }
    }
    Ok(())
}

/// `text` without `prefix` at its start, letter case ignored.
fn strip_prefix_ignoring_case<'t>(text: &'t [u8], prefix: &[u8]) -> Option<&'t [u8]> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| text.get(prefix.len()..))
        .flatten()
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};

    use super::{FetchSite, fetch_site, keyless};

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn s3_3_sec_fetch_site_is_read() {
        assert_eq!(fetch_site(&headers(&[])), FetchSite::Absent);
        for value in ["same-origin", "none", "Same-Origin", " none "] {
            assert_eq!(
                fetch_site(&headers(&[("sec-fetch-site", value)])),
                FetchSite::SameOriginOrNone,
                "{value}"
            );
        }
        for value in ["same-site", "cross-site", "", "same-origin, cross-site"] {
            assert_eq!(
                fetch_site(&headers(&[("sec-fetch-site", value)])),
                FetchSite::Other,
                "{value}"
            );
        }
        assert_eq!(
            fetch_site(&headers(&[
                ("sec-fetch-site", "none"),
                ("sec-fetch-site", "cross-site")
            ])),
            FetchSite::Other
        );
    }

    #[test]
    fn c10_2_s3_2_keyless_conditions_and_their_messages() {
        let host = ("host", "127.0.0.1:8081");
        for pairs in [
            vec![host],
            vec![host, ("sec-fetch-site", "same-origin")],
            vec![host, ("sec-fetch-site", "none")],
            vec![host, ("origin", "http://127.0.0.1:8081")],
            vec![host, ("origin", "https://127.0.0.1:8081")],
            vec![
                ("host", "LocalHost:8081"),
                ("origin", "http://localhost:8081"),
            ],
        ] {
            assert!(keyless(&headers(&pairs)).is_ok(), "{pairs:?}");
        }
        for (pairs, message) in [
            (
                vec![host, ("sec-fetch-site", "cross-site")],
                "An API key is required: cross-site browser requests need a key.",
            ),
            (
                vec![host, ("sec-fetch-site", "same-site")],
                "An API key is required: cross-site browser requests need a key.",
            ),
            (
                vec![host, ("origin", "http://evil.example")],
                "An API key is required: browser requests from other sites need a key.",
            ),
            (
                vec![host, ("origin", "null")],
                "An API key is required: browser requests from other sites need a key.",
            ),
            (
                vec![host, ("origin", "http://127.0.0.1:8082")],
                "An API key is required: browser requests from other sites need a key.",
            ),
            (
                vec![host, ("origin", "ftp://127.0.0.1:8081")],
                "An API key is required: browser requests from other sites need a key.",
            ),
            (
                vec![("origin", "http://127.0.0.1:8081")],
                "An API key is required: browser requests from other sites need a key.",
            ),
        ] {
            let refusal = keyless(&headers(&pairs)).unwrap_err();
            assert_eq!(refusal.object()["message"], message, "{pairs:?}");
            assert_eq!(refusal.object()["code"], "unauthorized");
        }
    }
}
