//! Chosen answers: a rule makes the fake Hugging Face or GitHub answer a
//! matching request with a status, headers and body of the test's choosing
//! (an error status, a rate limit, a gated repo), instead of its normal
//! answer.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// One chosen answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    /// The method it applies to, such as `GET` or `HEAD`; any when absent.
    pub method: Option<String>,
    /// It applies to requests whose path (without the query) starts with
    /// this.
    pub path_prefix: String,
    /// It applies only to the first this many matching requests; to every
    /// one when absent.
    pub times: Option<u32>,
    /// The status of the answer.
    pub status: u16,
    /// Headers of the answer.
    pub headers: BTreeMap<String, String>,
    /// The body of the answer.
    pub body: String,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            method: None,
            path_prefix: "/".to_owned(),
            times: None,
            status: 500,
            headers: BTreeMap::new(),
            body: String::new(),
        }
    }
}

impl Rule {
    /// A rule answering `status` with `body` to every request whose path
    /// starts with `path_prefix`.
    #[must_use]
    pub fn new(path_prefix: &str, status: u16, body: &str) -> Self {
        Self {
            path_prefix: path_prefix.to_owned(),
            status,
            body: body.to_owned(),
            ..Self::default()
        }
    }

    /// The same rule, for only the first `times` matching requests.
    #[must_use]
    pub fn times(mut self, times: u32) -> Self {
        self.times = Some(times);
        self
    }

    /// The same rule, with a header added to its answer.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.insert(name.to_owned(), value.to_owned());
        self
    }

    fn matches(&self, method: &str, path: &str) -> bool {
        self.method
            .as_deref()
            .is_none_or(|wanted| wanted.eq_ignore_ascii_case(method))
            && path.starts_with(&self.path_prefix)
    }
}

/// How often each rule (by its place in the list) has been used.
#[derive(Debug, Default)]
pub(crate) struct RuleCounts(Mutex<HashMap<usize, u32>>);

impl RuleCounts {
    /// The first rule in `rules` that applies to this request, counting it
    /// as used.
    pub(crate) fn pick(&self, rules: &[Rule], method: &str, path: &str) -> Option<Rule> {
        let mut counts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for (index, rule) in rules.iter().enumerate() {
            if !rule.matches(method, path) {
                continue;
            }
            let used = counts.entry(index).or_insert(0);
            if rule.times.is_some_and(|times| *used >= times) {
                continue;
            }
            *used += 1;
            return Some(rule.clone());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Rule, RuleCounts};

    #[test]
    fn rules_match_method_prefix_and_count() {
        let rules = vec![
            Rule {
                method: Some("HEAD".to_owned()),
                ..Rule::new("/a", 404, "")
            },
            Rule::new("/a/b", 503, "busy").times(2),
        ];
        let counts = RuleCounts::default();
        assert_eq!(counts.pick(&rules, "head", "/a/x").unwrap().status, 404);
        assert_eq!(counts.pick(&rules, "GET", "/a/b/c").unwrap().status, 503);
        assert_eq!(counts.pick(&rules, "GET", "/a/b/c").unwrap().status, 503);
        assert!(counts.pick(&rules, "GET", "/a/b/c").is_none());
        assert!(counts.pick(&rules, "GET", "/z").is_none());
    }
}
