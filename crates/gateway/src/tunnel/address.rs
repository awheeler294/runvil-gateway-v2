//! Finding the public address in `cloudflared`'s output (S-3.21). Cloudflare's
//! quick-tunnel page says only that `cloudflared` prints the
//! `trycloudflare.com` address (decision 617: read for that line), so the
//! Gateway looks for it on each line, but takes only a quick tunnel's own
//! name, never an address `cloudflared` names for another reason:
//!
//! - the line is no error line: it holds no `ERR`, `error` or `failed`
//!   (letter case ignored), and no quote comes before the address (an
//!   error quotes the address it failed to reach, such as
//!   `Post "https://api.trycloudflare.com/tunnel"`);
//! - the name is one label of letters, digits and dashes with at least one
//!   dash inside it, as quick tunnels are named (`calm-river-sun`), so
//!   `api`, `www` or any other one-word name of Cloudflare's own service
//!   never counts; `api` and `www` are refused by name too.

/// The domain every quick tunnel's address is under.
const DOMAIN: &str = ".trycloudflare.com";

/// Names that are Cloudflare's own service, never a quick tunnel.
const SERVICE_NAMES: [&str; 2] = ["api", "www"];

/// The quick-tunnel address `line` reports, in lower case: `https://<name>
/// .trycloudflare.com`, ending there, on a line that is no error line.
pub(crate) fn find(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("failed") || line.contains("ERR") {
        return None;
    }
    let mut rest = lower.as_str();
    while let Some(at) = rest.find("https://") {
        let before = &rest[..at];
        let after = &rest[at + "https://".len()..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.'))
            .unwrap_or(after.len());
        let host = after[..end].trim_end_matches('.');
        if !before.contains(['"', '\''])
            && host.strip_suffix(DOMAIN).is_some_and(quick_tunnel_name)
            && !after[end..].starts_with(['@', ':'])
        {
            return Some(format!("https://{host}"));
        }
        rest = after;
    }
    None
}

/// Whether `name` (lower case) is a quick tunnel's: one label of letters,
/// digits and dashes, with a dash inside it, not a service name.
fn quick_tunnel_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.contains('-')
        && !SERVICE_NAMES.contains(&name)
}

/// The host name of `address` (`https://<host>`).
pub(crate) fn host(address: &str) -> &str {
    address.strip_prefix("https://").unwrap_or(address)
}

#[cfg(test)]
#[path = "address-tests.rs"]
mod tests;
