//! `[server]` (S-2.21, S-2.28, S-2.29): where to listen, the key, loopback
//! trust, home-network access and the request size limit, each defaulted
//! and checked (S-2.4). The kinds and ranges are checked before by
//! [`super::schema`].

use std::net::SocketAddr;

use serde::Deserialize;

use super::{ApiKey, DEFAULT_BIND, DEFAULT_MAX_REQUEST_MB};

/// `[server] lan_port` when left out (S-2.28).
pub(crate) const DEFAULT_LAN_PORT: u16 = 8090;

/// `[server]` as written.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Server {
    bind: Option<String>,
    pub(super) api_key: Option<String>,
    max_request_mb: Option<u64>,
    trust_loopback: Option<bool>,
    lan_access: Option<bool>,
    lan_port: Option<u16>,
}

/// `[server]` defaulted and checked; `bind` and `api_key` are `None` when
/// they have a problem, which is added to the problems.
#[derive(Debug)]
pub(super) struct Checked {
    pub(super) bind: Option<SocketAddr>,
    pub(super) api_key: Option<ApiKey>,
    /// The largest request body, in bytes.
    pub(super) request_limit: usize,
    pub(super) trust_loopback: bool,
    /// The home-network port while `lan_access` is on.
    pub(super) home_network: Option<u16>,
}

impl Server {
    /// Every value, defaulted and checked; `key_written` says whether
    /// `api_key` was written at all. Each problem is added to `problems`.
    pub(super) fn checked(self, key_written: bool, problems: &mut Vec<String>) -> Checked {
        let bind_text = self.bind.as_deref().unwrap_or(DEFAULT_BIND);
        let bind = bind_text.trim().parse::<SocketAddr>().ok();
        if bind.is_none() {
            problems.push(format!(
                "server.bind: expected an address and port such as {DEFAULT_BIND}, found {bind_text:?}"
            ));
        }
        let api_key = match self.api_key {
            None => {
                if !key_written {
                    problems.push("server.api_key is missing".to_owned());
                }
                None
            }
            Some(key) if key.is_empty() => {
                problems.push("server.api_key must not be empty".to_owned());
                None
            }
            Some(key) if key.contains(['\r', '\n']) => {
                problems.push("server.api_key must not hold a line break".to_owned());
                None
            }
            Some(key) => Some(ApiKey(key)),
        };
        let request_limit = self
            .max_request_mb
            .unwrap_or(DEFAULT_MAX_REQUEST_MB)
            .saturating_mul(1024 * 1024);
        Checked {
            bind,
            api_key,
            request_limit: usize::try_from(request_limit).unwrap_or(usize::MAX),
            trust_loopback: self.trust_loopback.unwrap_or(true),
            home_network: self
                .lan_access
                .unwrap_or(false)
                .then(|| self.lan_port.unwrap_or(DEFAULT_LAN_PORT)),
        }
    }
}

#[cfg(test)]
#[path = "server-tests.rs"]
mod tests;
