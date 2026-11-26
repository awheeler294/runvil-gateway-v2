//! S-23.9 steps 1 and 2: a search request checked before the provider is
//! asked (C-6.2), then given the configured defaults.
//!
//! Step 1 ([`Asked::checked`]): the body is a JSON object with only the
//! fields of C-6.1; `query` trimmed, 1 to 512 characters (not bytes);
//! `freshness` as S-23.8 says (`""` meaning none for this search);
//! `safesearch` `off`, `moderate` or `strict`; `country` two ASCII
//! letters and `search_lang` two or three, kept as sent; each
//! `include_domains` and `exclude_domains` item a bare domain name, kept in
//! lower case; a field sent as `null` counts as left out (decision 491).
//! Each refusal is one message starting `web_search: `, for the route's
//! 400 `malformed_request`; a refused value is quoted at most
//! [`QUOTED`] characters long.
//!
//! Step 2 ([`Asked::with_defaults`]): `count`, a JSON number, is
//! `default_count` when left out, else its whole part held to 1 to
//! `max_count` (decision 492); `freshness` and `safesearch` left out take
//! the configured defaults, none when those are `""`.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the search route uses it (milestone 16.27)")
)]

use serde_json::{Map, Value};

use crate::settings::web_search::{WebSearch, is_freshness};

/// The fields C-6.1 lists.
const FIELDS: [&str; 8] = [
    "query",
    "count",
    "freshness",
    "country",
    "search_lang",
    "safesearch",
    "include_domains",
    "exclude_domains",
];

/// The longest `query`, in characters (S-23.9).
const QUERY_LIMIT: usize = 512;

/// The most characters of a refused value a message quotes.
const QUOTED: usize = 64;

/// A request that passed step 1.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Asked {
    /// `query`, trimmed.
    pub(crate) query: String,
    /// `count` as sent, when sent.
    pub(crate) count: Option<f64>,
    /// `freshness`, when sent; `""` means none.
    pub(crate) freshness: Option<String>,
    /// `safesearch`, when sent.
    pub(crate) safesearch: Option<String>,
    /// `country`, when sent.
    pub(crate) country: Option<String>,
    /// `search_lang`, when sent.
    pub(crate) search_lang: Option<String>,
    /// `include_domains`, in lower case.
    pub(crate) include_domains: Vec<String>,
    /// `exclude_domains`, in lower case.
    pub(crate) exclude_domains: Vec<String>,
}

/// A search after step 2: what to ask the provider for and keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prepared {
    /// `query`, trimmed.
    pub(crate) query: String,
    /// How many results the reply may hold: 1 to `max_count`.
    pub(crate) count: u32,
    /// The freshness to ask for, if any.
    pub(crate) freshness: Option<String>,
    /// The safe search to ask for, if any.
    pub(crate) safesearch: Option<String>,
    /// The country to ask for, if any.
    pub(crate) country: Option<String>,
    /// The language to ask for, if any.
    pub(crate) search_lang: Option<String>,
    /// Only results from these domains or their subdomains, when not empty.
    pub(crate) include_domains: Vec<String>,
    /// No results from these domains or their subdomains.
    pub(crate) exclude_domains: Vec<String>,
}

impl Asked {
    /// Step 1: `body` checked, or the refusal's message.
    pub(crate) fn checked(body: &Value) -> Result<Self, String> {
        let Some(body) = body.as_object() else {
            return Err("web_search: the body must be a JSON object".to_owned());
        };
        if let Some(unknown) = body.keys().find(|key| !FIELDS.contains(&key.as_str())) {
            return Err(format!("web_search: unknown field {}", quoted(unknown)));
        }
        let query = match given(body, "query") {
            None => return Err("web_search: query is required".to_owned()),
            Some(query) => query
                .as_str()
                .ok_or("web_search: query must be text")?
                .trim(),
        };
        if query.is_empty() {
            return Err("web_search: query is empty".to_owned());
        }
        if query.chars().count() > QUERY_LIMIT {
            return Err(format!(
                "web_search: query is longer than {QUERY_LIMIT} characters"
            ));
        }
        let count = match given(body, "count") {
            None => None,
            Some(count) => Some(count.as_f64().ok_or("web_search: count must be a number")?),
        };
        let freshness = text(
            body,
            "freshness",
            |value| value.is_empty() || is_freshness(value),
            "is not one of pd, pw, pm, py or a date range",
        )?;
        let safesearch = text(
            body,
            "safesearch",
            |value| matches!(value, "off" | "moderate" | "strict"),
            "is not off, moderate or strict",
        )?;
        let country = text(
            body,
            "country",
            |value| letters(value, 2..=2),
            "is not two letters",
        )?;
        let search_lang = text(
            body,
            "search_lang",
            |value| letters(value, 2..=3),
            "is not two or three letters",
        )?;
        Ok(Self {
            query: query.to_owned(),
            count,
            freshness,
            safesearch,
            country,
            search_lang,
            include_domains: domains(body, "include_domains")?,
            exclude_domains: domains(body, "exclude_domains")?,
        })
    }

    /// Step 2: the search with `search`'s defaults.
    pub(crate) fn with_defaults(self, search: &WebSearch) -> Prepared {
        let most = search.max_count.max(1);
        let count = match self.count {
            None => search.default_count.clamp(1, most),
            // `as` saturates, and NaN gives 0: the whole part, held.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a float to u32 cast saturates, which is the holding wanted"
            )]
            Some(count) => (count.trunc() as u32).clamp(1, most),
        };
        let default = |configured: &str| (!configured.is_empty()).then(|| configured.to_owned());
        let freshness = match self.freshness {
            Some(given) => (!given.is_empty()).then_some(given),
            None => default(&search.default_freshness),
        };
        Prepared {
            query: self.query,
            count,
            freshness,
            safesearch: self
                .safesearch
                .or_else(|| default(&search.default_safesearch)),
            country: self.country,
            search_lang: self.search_lang,
            include_domains: self.include_domains,
            exclude_domains: self.exclude_domains,
        }
    }
}

/// The field `name` of `body`, unless left out or `null`.
fn given<'a>(body: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    body.get(name).filter(|value| !value.is_null())
}

/// The text field `name` of `body` when given, once `ok` accepts it; else
/// the refusal, the value quoted before `why`.
fn text(
    body: &Map<String, Value>,
    name: &str,
    ok: impl Fn(&str) -> bool,
    why: &str,
) -> Result<Option<String>, String> {
    let Some(value) = given(body, name) else {
        return Ok(None);
    };
    let value = value
        .as_str()
        .ok_or_else(|| format!("web_search: {name} must be text"))?;
    if ok(value) {
        Ok(Some(value.to_owned()))
    } else {
        Err(format!("web_search: {name} {} {why}", quoted(value)))
    }
}

/// Whether `value` is ASCII letters only, as many as `length` allows.
fn letters(value: &str, length: std::ops::RangeInclusive<usize>) -> bool {
    length.contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// The domain list `name` of `body`, in lower case; empty when left out.
fn domains(body: &Map<String, Value>, name: &str) -> Result<Vec<String>, String> {
    let Some(list) = given(body, name) else {
        return Ok(Vec::new());
    };
    let list = list
        .as_array()
        .ok_or_else(|| format!("web_search: {name} must be a list of domain names"))?;
    list.iter()
        .map(|item| match item.as_str() {
            Some(domain) if is_domain(domain) => Ok(domain.to_ascii_lowercase()),
            Some(domain) => Err(quoted(domain)),
            None => Err(shortened(&item.to_string())),
        })
        .collect::<Result<_, _>>()
        .map_err(|shown| format!("web_search: {name} item {shown} is not a bare domain name"))
}

/// Whether `value` is a bare domain name (decision 491): at most 253
/// characters, at least two labels separated by `.`, each 1 to 63 ASCII
/// letters, digits and hyphens, not starting or ending with a hyphen; so
/// no scheme, port, path, spaces or trailing dot.
fn is_domain(value: &str) -> bool {
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    value.len() <= 253 && value.split('.').count() >= 2 && value.split('.').all(label)
}

/// `value` in double quotes, cut to [`QUOTED`] characters.
fn quoted(value: &str) -> String {
    format!("\"{}\"", shortened(value))
}

/// `value` cut to [`QUOTED`] characters, with `…` when cut.
fn shortened(value: &str) -> String {
    match value.char_indices().nth(QUOTED) {
        Some((at, _)) => format!("{}…", value.get(..at).unwrap_or_default()),
        None => value.to_owned(),
    }
}

#[cfg(test)]
#[path = "request-tests.rs"]
mod tests;
