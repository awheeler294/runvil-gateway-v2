//! The proxy rule of the clients for places off this computer (GitHub,
//! Hugging Face; spec R-7, OVERNIGHT-DECISIONS.md 143): a release build
//! follows the computer's proxy settings, except that this computer's own
//! addresses (`localhost` and loopback addresses, such as a local mirror in
//! `[hf] base_url`) always go direct, even when the environment or Windows'
//! Internet settings name a proxy (the owner's answer, OVERNIGHT-DECISIONS.md
//! 163). The rule is checked for each request, redirects included.

use std::sync::Arc;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use hyper_util::client::proxy::matcher::{Intercept, Matcher};
use reqwest::{ClientBuilder, Proxy, Url};

use crate::download::hub::on_loopback;

/// Where the proxy settings send a request for an address: `Some` proxy
/// (with its user and password), or `None` for a direct request.
pub(crate) type Settings = Arc<dyn Fn(&Url) -> Option<Url> + Send + Sync>;

/// `builder` sending each request as `settings` say, except a request for
/// this computer's own addresses, which always goes direct.
pub(crate) fn through(builder: ClientBuilder, settings: Settings) -> ClientBuilder {
    builder.proxy(Proxy::custom(move |url: &Url| {
        if on_loopback(url) {
            None
        } else {
            settings(url)
        }
    }))
}

/// The computer's proxy settings, read once when called, as reqwest's own
/// `system-proxy` reads them: the `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`
/// and `NO_PROXY` variables, else Windows' Internet settings. Only release
/// builds call this; tests never read the computer's settings (spec R-42).
pub(crate) fn computer() -> Settings {
    let matcher = Matcher::from_system();
    Arc::new(move |url: &Url| named(&matcher, url))
}

/// The proxy `matcher` names for `url`, as an address carrying the proxy's
/// user and password, if any.
pub(crate) fn named(matcher: &Matcher, url: &Url) -> Option<Url> {
    let uri: hyper::Uri = url.as_str().parse().ok()?;
    let found = matcher.intercept(&uri)?;
    let mut proxy = Url::parse(&found.uri().to_string()).ok()?;
    if let Some((user, password)) = credentials(&found) {
        // reqwest hands the address back to hyper-util, which reads its
        // escapes again: a `%` of the user or password is written `%25`
        // (the URL library escapes the other characters it must).
        let password = password.replace('%', "%25");
        proxy.set_username(&user.replace('%', "%25")).ok()?;
        proxy
            .set_password(Some(password.as_str()).filter(|text| !text.is_empty()))
            .ok()?;
    }
    Some(proxy)
}

/// The user and password `found` carries: as they are for a SOCKS proxy,
/// read back from the `Basic` header for an HTTP one.
fn credentials(found: &Intercept) -> Option<(String, String)> {
    if let Some((user, password)) = found.raw_auth() {
        return Some((user.to_owned(), password.to_owned()));
    }
    let header = found.basic_auth()?.to_str().ok()?;
    let encoded = header.strip_prefix("Basic ")?;
    let decoded = String::from_utf8(BASE64_STANDARD.decode(encoded).ok()?).ok()?;
    let (user, password) = decoded.split_once(':')?;
    Some((user.to_owned(), password.to_owned()))
}

#[cfg(test)]
#[path = "proxy-tests.rs"]
mod tests;
