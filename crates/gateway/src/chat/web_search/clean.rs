//! S-23.9 step 4, the results cleaned in the spec's order, and C-6.1's
//! reply.
//!
//! For each result: its text cleaned ([`super::text`]) and cut to 512
//! characters for `title`, 4,096 for `description`, 1,024 for each of the
//! first 8 `extra_snippets` and 64 for `age`; with `strip_tracking`, the
//! link's query parameters named `fbclid`, `gclid`, `mc_cid` or `mc_eid`,
//! or starting `utm_`, removed; `site_name` the provider's own when it
//! gives one, else the link's host (decision 495); a link that is not an
//! `http` or `https` address, or is longer than 2,048 characters, dropped;
//! `include_domains` and `exclude_domains` keeping or dropping results
//! whose host (in lower case, without trailing `.`s) is the domain or one
//! of its subdomains. Then at most
//! `max_per_host` results per host, compared without case (decision 496),
//! up to the search's `count`.
//!
//! The link is trimmed and, apart from the tracking parameters, given as
//! the provider wrote it; it is only parsed to check it. `age` and
//! `site_name` are left out of the reply when empty after cleaning.

use std::collections::HashMap;

use reqwest::Url;
use schemars::JsonSchema;
use serde::Serialize;

use super::answer::Found;
use super::request::Prepared;
use super::text::cleaned;
use crate::settings::web_search::WebSearch;

/// The longest `title`, in characters.
const TITLE: usize = 512;
/// The longest `description`, in characters.
const DESCRIPTION: usize = 4096;
/// The most `extra_snippets` kept.
const SNIPPETS: usize = 8;
/// The longest extra snippet, in characters.
const SNIPPET: usize = 1024;
/// The longest `age`, in characters.
const AGE: usize = 64;
/// The longest link, in characters.
const LINK: usize = 2048;
/// The tracking parameters removed by name; any starting `utm_` too.
const TRACKING: [&str; 4] = ["fbclid", "gclid", "mc_cid", "mc_eid"];

/// C-6.1's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "WebSearchReply")]
pub(crate) struct Reply {
    /// The trimmed query.
    pub(crate) query: String,
    /// The cleaned results.
    pub(crate) results: Vec<Hit>,
}

/// One cleaned result, its fields in C-6.1's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "WebSearchResult")]
pub(crate) struct Hit {
    /// The title; `""` when none.
    pub(crate) title: String,
    /// The link.
    pub(crate) url: String,
    /// The description; `""` when none.
    pub(crate) description: String,
    /// The age, only when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) age: Option<String>,
    /// The site's name, only when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) site_name: Option<String>,
    /// The extra snippets; empty when none.
    pub(crate) extra_snippets: Vec<String>,
}

/// The reply for `search` from the provider's results `found`.
pub(crate) fn reply(search: &Prepared, settings: &WebSearch, found: Vec<Found>) -> Reply {
    let limit = usize::try_from(search.count).unwrap_or(usize::MAX);
    let per_host = usize::try_from(settings.max_per_host).unwrap_or(usize::MAX);
    let mut seen: HashMap<String, usize> = HashMap::new();
    let results = found
        .into_iter()
        .filter_map(|found| hit(found, settings.strip_tracking))
        .filter(|(_, host)| wanted(host, search))
        .filter(|(_, host)| {
            let count = seen.entry(host.clone()).or_default();
            *count += 1;
            *count <= per_host
        })
        .map(|(hit, _)| hit)
        .take(limit)
        .collect();
    Reply {
        query: search.query.clone(),
        results,
    }
}

/// `found` cleaned, with its link's host in lower case; `None` when its
/// link is not kept.
fn hit(found: Found, strip_tracking: bool) -> Option<(Hit, String)> {
    let text = |value: Option<String>, limit: usize| cleaned(&value.unwrap_or_default(), limit);
    let given = |value: String| (!value.is_empty()).then_some(value);
    let title = text(found.title, TITLE);
    let description = text(found.description, DESCRIPTION);
    let extra_snippets = found
        .extra_snippets
        .iter()
        .take(SNIPPETS)
        .map(|snippet| cleaned(snippet, SNIPPET))
        .collect();
    let age = given(text(found.age, AGE));
    let site_name = given(text(found.site_name, usize::MAX));
    let url = match found.url.trim() {
        link if strip_tracking => untracked(link),
        link => link.to_owned(),
    };
    let parsed = Url::parse(&url).ok()?;
    // `example.com.` is `example.com`.
    let host = parsed.host_str()?;
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if !matches!(parsed.scheme(), "http" | "https") || url.chars().count() > LINK {
        return None;
    }
    let hit = Hit {
        title,
        url,
        description,
        age,
        site_name: site_name.or_else(|| given(host.clone())),
        extra_snippets,
    };
    Some((hit, host))
}

/// `link` without its tracking parameters; the `?` goes too when none is
/// left.
fn untracked(link: &str) -> String {
    let (before, fragment) = match link.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (link, None),
    };
    let mut out = match before.split_once('?') {
        None => before.to_owned(),
        Some((path, query)) => {
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| {
                    let name = pair.split_once('=').map_or(*pair, |(name, _)| name);
                    !(TRACKING.contains(&name) || name.starts_with("utm_"))
                })
                .collect();
            if kept.is_empty() {
                path.to_owned()
            } else {
                format!("{path}?{}", kept.join("&"))
            }
        }
    };
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

/// Whether `host` passes `search`'s domain lists; an empty host is
/// within no domain.
fn wanted(host: &str, search: &Prepared) -> bool {
    let within = |domain: &String| {
        !host.is_empty()
            && (host == domain
                || host
                    .strip_suffix(domain.as_str())
                    .is_some_and(|start| start.ends_with('.')))
    };
    (search.include_domains.is_empty() || search.include_domains.iter().any(within))
        && !search.exclude_domains.iter().any(within)
}

#[cfg(test)]
#[path = "clean-tests.rs"]
mod tests;
