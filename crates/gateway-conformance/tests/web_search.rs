//! Web search from outside (milestones 16.27 to 16.38, feature 31): `POST
//! /v1/tools/web_search` (C-6.1, C-6.2, S-23.8, S-23.9) answered through
//! the fake online provider, which stands in for Brave Search at a
//! `base_url` written in `[tools.web_search]` (never the real Brave).
//!
//! One module per part: `setup.rs` (the fake and Gateway each test
//! starts), `answers.rs` (the 404 without the section, the 400 for a bad
//! request, the 503 with no key, a search answered by the fake, keyless use
//! from this computer (S-3.2) and the refusal of another website (S-3.18),
//! and a section and key set up by a staged edit taking effect at apply
//! (S-2.9), with the key reaching the fake and nowhere else (S-3.15)), and
//! `failures.rs` (the provider's failures, its own errors (S-4.18) and
//! redirects, milestone 16.28), and `harness.rs` (the Harness client's real
//! `GatewaySearch` against the Gateway, C-17.1, milestone 16.29), and
//! `plain_http.rs` (a plain `http://` address off this computer refused,
//! milestone 16.38).

#[cfg(test)]
#[path = "web_search/setup.rs"]
mod setup;

#[cfg(test)]
#[path = "web_search/harness.rs"]
mod harness;

#[cfg(test)]
#[path = "web_search/answers.rs"]
mod answers;

#[cfg(test)]
#[path = "web_search/failures.rs"]
mod failures;

#[cfg(test)]
#[path = "web_search/plain_http.rs"]
mod plain_http;
