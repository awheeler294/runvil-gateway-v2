//! The live connection `GET /v1/realtime?intent=transcription` (C-9.1,
//! S-23.1): its upgrade request's query check ([`query`]) and its events
//! ([`wire`]).

pub(super) mod query;
#[cfg_attr(not(test), expect(dead_code, reason = "used from milestone 20.10"))]
mod wire;
