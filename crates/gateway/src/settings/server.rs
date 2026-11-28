//! `[server]` (S-2.21, S-2.28, S-2.29): where to listen, the key, loopback
//! trust, home-network access, the request size limit, the log level
//! (E-1.23), the request monitor (S-21.14), the allowed websites
//! (S-3.19) and the public address (S-3.21), each defaulted
//! and checked (S-2.4). The kinds and ranges are checked before by
//! [`super::schema`].

use std::net::SocketAddr;

use serde::Deserialize;
use tracing::level_filters::LevelFilter;

use super::problem::{Place, Problems};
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
    log_level: Option<String>,
    cloud_models_url: Option<String>,
    request_monitor: Option<bool>,
    cors_origins: Option<Vec<String>>,
    public_tunnel: Option<bool>,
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
    /// How much the log records (E-1.23).
    pub(super) log_level: LevelFilter,
    /// `cloud_models_url`, when written and not blank (E-1.23).
    pub(super) cloud_models_url: Option<String>,
    /// `request_monitor`, default true (S-2.21, S-21.14).
    pub(super) request_monitor: bool,
    /// `cors_origins`, default empty (S-3.19).
    pub(super) cors_origins: Vec<String>,
    /// `public_tunnel`, default false (S-3.21).
    pub(super) public_tunnel: bool,
}

impl Server {
    /// Every value, defaulted and checked. Each problem is added to
    /// `problems`. A key not written at all is no problem: the Gateway then
    /// uses its own (S-2.15).
    pub(super) fn checked(self, problems: &mut Problems) -> Checked {
        let bind_text = self.bind.as_deref().unwrap_or(DEFAULT_BIND);
        let bind = bind_text.trim().parse::<SocketAddr>().ok();
        if bind.is_none() {
            problems.at(Place::key(&["server", "bind"]), format!(
                "server.bind: expected an address and port such as {DEFAULT_BIND}, found {bind_text:?}"
            ));
        }
        let key_at = || Place::key(&["server", "api_key"]);
        let api_key = match self.api_key {
            None => None,
            Some(key) if key.is_empty() => {
                problems.at(key_at(), "server.api_key must not be empty");
                None
            }
            Some(key) if key.contains(['\r', '\n']) => {
                problems.at(key_at(), "server.api_key must not hold a line break");
                None
            }
            Some(key) => Some(ApiKey(key)),
        };
        let request_limit = self
            .max_request_mb
            .unwrap_or(DEFAULT_MAX_REQUEST_MB)
            .saturating_mul(1024 * 1024);
        // The values are checked before (`super::keys`).
        let log_level = match self.log_level.as_deref() {
            Some("error") => LevelFilter::ERROR,
            Some("warn") => LevelFilter::WARN,
            Some("debug") => LevelFilter::DEBUG,
            Some("trace") => LevelFilter::TRACE,
            _ => LevelFilter::INFO,
        };
        Checked {
            log_level,
            request_monitor: self.request_monitor.unwrap_or(true),
            cors_origins: self.cors_origins.unwrap_or_default(),
            public_tunnel: self.public_tunnel.unwrap_or(false),
            cloud_models_url: self
                .cloud_models_url
                .map(|url| url.trim().to_owned())
                .filter(|url| !url.is_empty()),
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
