//! Web search, `POST /v1/tools/web_search` (feature 31; C-6.1, C-6.2,
//! S-23.9), under `chat` beside the online relay whose limits and error
//! rules it shares (decision 487).
//!
//! Built so far: the request's checks and its defaults (S-23.9 steps 1
//! and 2, [`request`], milestone 16.25); Brave's answer read field by
//! field ([`answer`]), its results cleaned (step 4, [`clean`] and
//! [`text`]) into C-6.1's reply (milestone 16.26). The settings in effect
//! are [`crate::settings::web_search`]. Not built yet: reading each
//! result's title, description, age, extra snippets and site name from
//! Brave's answer (their names wait for the owner's question 2), asking
//! the provider and the route itself (milestones 16.27 and 16.28).

pub(crate) mod answer;
pub(crate) mod clean;
pub(crate) mod request;
pub(crate) mod text;
