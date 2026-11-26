//! Web search, `POST /v1/tools/web_search` (feature 31; C-6.1, C-6.2,
//! S-23.9), under `chat` beside the online relay whose limits and error
//! rules it shares (decision 487).
//!
//! Built so far (milestone 16.25): the request's checks and its defaults
//! (S-23.9 steps 1 and 2, [`request`]). The settings in effect are
//! [`crate::settings::web_search`]. Not built yet: asking the provider,
//! cleaning its results and the route itself (milestones 16.26 to 16.28).

pub(crate) mod request;
