//! The live connection `GET /v1/realtime?intent=transcription` (C-9.1,
//! S-23.1): its upgrade request's query check ([`query`]), the open
//! sessions' places ([`registry`]), a session's connection ([`socket`]),
//! the session itself ([`session`]: its input, items and results) and its
//! events ([`wire`]), ported from Vinnie's `stt/api/src/realtime/`.

mod errors;
mod input;
mod item;
pub(super) mod query;
pub(super) mod registry;
#[cfg(test)]
mod replay;
mod result_mailbox;
mod session;
pub(super) mod socket;
mod wire;
