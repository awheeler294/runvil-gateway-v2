//! Chats to a model on an Anthropic connection, from outside (milestone
//! 16.10, feature 29a part 29a-2 b): `POST /v1/chat/completions` is
//! translated into Anthropic's Messages format and sent to
//! `<base_url>/messages` with `x-api-key` and `anthropic-version` (S-16.1,
//! S-16.6, S-16.11 to S-16.15), and the answer is translated back, plain
//! (S-16.16) or streamed (S-16.17, S-16.23, S-8.9), within the time limits
//! (S-8.2, S-8.5 to S-8.7, S-16.10), with the errors of S-16.21 and S-16.22.
//! The fake provider's Anthropic mode stands in for Anthropic.
//!
//! One module per part: `setup.rs` (the Gateway and fake each test
//! starts), `sending.rs` (what Anthropic receives), `replies.rs` (the
//! translated answers), `failures.rs` (S-16.21's errors), `redirects.rs` (S-16.12), `limits.rs`
//! (the time limits, the bug report runvil#70, and the key kept out of the
//! log) and `connect.rs` (Anthropic connected as the page connects it,
//! milestone 16.13), and `native.rs` (Anthropic's own format passed on,
//! `/v1/messages` and its count, milestone 19.13).

#[cfg(test)]
#[path = "online_anthropic/setup.rs"]
mod setup;

#[cfg(test)]
#[path = "online_anthropic/sending.rs"]
mod sending;

#[cfg(test)]
#[path = "online_anthropic/replies.rs"]
mod replies;

#[cfg(test)]
#[path = "online_anthropic/failures.rs"]
mod failures;

#[cfg(test)]
#[path = "online_anthropic/limits.rs"]
mod limits;

#[cfg(test)]
#[path = "online_anthropic/redirects.rs"]
mod redirects;

#[cfg(test)]
#[path = "online_anthropic/connect.rs"]
mod connect;

#[cfg(test)]
#[path = "online_anthropic/native.rs"]
mod native;
