//! Chats to a model on a Gemini connection, from outside (milestone 21.2,
//! feature 29a part 29a-3 b): `POST /v1/chat/completions` is translated
//! into Google's Gemini format and sent to
//! `<base_url>/models/<upstream>:generateContent` (or
//! `:streamGenerateContent?alt=sse`) with the key as `x-goog-api-key`
//! (S-16.6, S-16.11 to S-16.13, S-16.18), and the answer is translated
//! back, plain (S-16.19) or streamed (S-16.20, S-16.23, S-8.9), within the
//! time limits (S-8.2, S-8.5 to S-8.7, S-16.10), with the errors of
//! S-16.21 and S-16.22. The fake provider's Gemini mode stands in for
//! Google.
//!
//! One module per part: `setup.rs` (the Gateway and fake each test
//! starts), `sending.rs` (what Google receives, the key only inside the
//! endpoint's place), `replies.rs` (the translated answers), `failures.rs`
//! (S-16.21's errors), `limits.rs` (the time limits, and the key kept out
//! of the log) and `connect.rs` (Gemini connected as the page connects it,
//! milestone 21.3).

#[cfg(test)]
#[path = "online_gemini/setup.rs"]
mod setup;

#[cfg(test)]
#[path = "online_gemini/sending.rs"]
mod sending;

#[cfg(test)]
#[path = "online_gemini/replies.rs"]
mod replies;

#[cfg(test)]
#[path = "online_gemini/failures.rs"]
mod failures;

#[cfg(test)]
#[path = "online_gemini/limits.rs"]
mod limits;

#[cfg(test)]
#[path = "online_gemini/connect.rs"]
mod connect;
