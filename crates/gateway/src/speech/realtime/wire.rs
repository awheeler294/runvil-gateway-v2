//! The live connection's events (C-9.2, C-9.3, S-23.10), ported from
//! Vinnie's `stt/api/src/realtime/wire*` (R-95): reading a client event
//! ([`client`]), the words both directions share and the `error` event
//! ([`vocabulary`]), the session's settings and the server events
//! ([`server`], [`server_events`]). A client event is read whole before
//! anything changes, so a refused one changes nothing (S-23.10).
//!
//! Left out from the old code: reading server events back (only its tests
//! did), the `error` server event as a type (errors go out through
//! `ClientError`) and reading an update twice (the session applies the
//! `SessionPatch` it was read into).

mod client;
mod server;
mod server_events;
mod vocabulary;

pub(super) use client::parse;
pub(super) use server::{EffectiveSession, ServerEvent};
pub(super) use vocabulary::{ClientError, ClientEvent, IdGenerator, SessionPatch};

#[cfg(test)]
#[path = "wire/fixture-tests.rs"]
mod fixture;
