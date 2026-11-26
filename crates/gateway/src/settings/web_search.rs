//! The web search in effect (feature 31, milestone 16.25): what
//! `[tools.web_search]` sets up (S-23.8), read once [`super::schema`] and
//! [`super::rules`] have checked it, with the key in effect.
//!
//! The key in effect (S-2.2) is the file's (a literal, or what its
//! `${NAME}` gives, S-2.3), else the key saved from the Settings page
//! (S-2.13); an empty one, or a saved one that cannot be read (S-2.14),
//! counts as none. It is worked out at start-up and again at each apply,
//! when the saved keys are read again ([`Settings::fill_saved`]), so a
//! changed section or key takes effect at apply (S-2.9), and it joins the
//! keys hidden from the log ([`Settings::provider_keys`], S-3.15).

use std::fmt;

use toml::{Table, Value};

use super::Settings;
use super::store::Saved;

/// The saved key's setting (S-2.13).
pub(crate) const SEARCH_KEY: &str = "tools.web_search.api_key";

/// `base_url` when left out (S-23.8).
pub(crate) const DEFAULT_BASE_URL: &str = "https://api.search.brave.com/res/v1";

/// The search provider (S-23.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Provider {
    /// Brave Search.
    Brave,
}

/// The search in effect. Its key is never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct WebSearch {
    /// `provider`: only Brave (S-23.8).
    pub(crate) provider: Provider,
    /// `base_url` without surrounding spaces or a trailing `/`.
    pub(crate) base_url: String,
    /// The key in effect (S-2.2); `None` when there is none.
    pub(crate) api_key: Option<String>,
    /// `default_count`: results when a request gives no `count`.
    pub(crate) default_count: u32,
    /// `max_count`: the most results a request can get.
    pub(crate) max_count: u32,
    /// `max_per_host`: the most results from one site.
    pub(crate) max_per_host: u32,
    /// `default_freshness`; `""` for none.
    pub(crate) default_freshness: String,
    /// `default_safesearch`; `""` for the provider's own.
    pub(crate) default_safesearch: String,
    /// `strip_tracking`.
    pub(crate) strip_tracking: bool,
}

impl fmt::Debug for WebSearch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebSearch")
            .field("provider", &self.provider)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .field("default_count", &self.default_count)
            .field("max_count", &self.max_count)
            .field("max_per_host", &self.max_per_host)
            .field("default_freshness", &self.default_freshness)
            .field("default_safesearch", &self.default_safesearch)
            .field("strip_tracking", &self.strip_tracking)
            .finish()
    }
}

impl WebSearch {
    /// The search the checked `[tools]` table sets up, with the file's key
    /// ([`Settings::fill_saved`] adds the saved one); `None` without a
    /// `[tools.web_search]` section.
    pub(crate) fn of(tools: Option<&Table>) -> Option<Self> {
        let section = tools?.get("web_search")?.as_table()?;
        let text = |key: &str| section.get(key).and_then(Value::as_str);
        let count = |key: &str, default: u32| {
            section
                .get(key)
                .and_then(Value::as_integer)
                .and_then(|count| u32::try_from(count).ok())
                .unwrap_or(default)
        };
        let base_url = text("base_url")
            .map(|url| url.trim().trim_end_matches('/'))
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_BASE_URL);
        Some(Self {
            provider: Provider::Brave,
            base_url: base_url.to_owned(),
            api_key: text("api_key")
                .filter(|key| !key.trim().is_empty())
                .map(str::to_owned),
            default_count: count("default_count", 10),
            max_count: count("max_count", 20),
            max_per_host: count("max_per_host", 2),
            default_freshness: text("default_freshness").unwrap_or_default().to_owned(),
            default_safesearch: text("default_safesearch").unwrap_or_default().to_owned(),
            strip_tracking: section
                .get("strip_tracking")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        })
    }
}

impl Settings {
    /// Takes `saved`, the keys saved from the Settings page as just read
    /// (at start-up or after an apply, S-2.13), into these settings: each
    /// connection and the web search with no key in the file uses its
    /// saved key when it can be read (S-2.2, S-2.14).
    pub(crate) fn fill_saved(&mut self, saved: Saved) {
        self.online.fill_saved(&saved);
        if let Some(search) = &mut self.web_search
            && search.api_key.is_none()
        {
            search.api_key = saved
                .value(SEARCH_KEY)
                .filter(|key| !key.trim().is_empty())
                .map(str::to_owned);
        }
        self.saved = saved;
    }

    /// The provider keys in effect: each connection's and the web
    /// search's, for the log to hide (S-3.15).
    pub(crate) fn provider_keys(&self) -> Vec<&str> {
        self.online
            .endpoints
            .iter()
            .filter_map(|endpoint| endpoint.api_key.as_deref())
            .chain(self.web_search.iter().filter_map(|s| s.api_key.as_deref()))
            .collect()
    }
}

/// Whether `text` is a freshness S-23.8 and S-23.9 accept, other than
/// `""`: `pd`, `pw`, `pm`, `py` or `YYYY-MM-DDtoYYYY-MM-DD`.
pub(crate) fn is_freshness(text: &str) -> bool {
    matches!(text, "pd" | "pw" | "pm" | "py")
        || text
            .split_once("to")
            .is_some_and(|(from, to)| is_date(from) && is_date(to))
}

/// Whether `text` is written `YYYY-MM-DD`.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

#[cfg(test)]
#[path = "web_search-tests.rs"]
mod tests;
