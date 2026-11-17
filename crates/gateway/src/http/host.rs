//! The `Host` check (C-1.5, S-3.5): while the Gateway listens on a loopback
//! address, a request must name this computer and the port it listens on.

/// Whether `authority` (a `Host` header's value, or a request target's
/// authority) is `127.0.0.1:<port>`, `[::1]:<port>` or `localhost:<port>`
/// (letter case ignored for `localhost`).
pub(crate) fn admitted(authority: &[u8], port: u16) -> bool {
    let Some(colon) = authority.iter().rposition(|&byte| byte == b':') else {
        return false;
    };
    let (host, digits) = (&authority[..colon], &authority[colon + 1..]);
    let named_port = (!digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
        .then(|| std::str::from_utf8(digits).ok()?.parse::<u16>().ok())
        .flatten();
    named_port == Some(port)
        && (host == b"127.0.0.1" || host == b"[::1]" || host.eq_ignore_ascii_case(b"localhost"))
}

#[cfg(test)]
mod tests {
    use super::admitted;

    #[test]
    fn s3_5_this_computer_with_the_right_port_is_admitted() {
        for host in [
            "127.0.0.1:8080",
            "[::1]:8080",
            "localhost:8080",
            "LocalHost:8080",
        ] {
            assert!(admitted(host.as_bytes(), 8080), "{host}");
        }
    }

    #[test]
    fn s3_5_other_names_ports_and_forms_are_refused() {
        for host in [
            "",
            "127.0.0.1",
            "localhost",
            "127.0.0.1:8081",
            "127.0.0.1:",
            "127.0.0.1:+8080",
            "127.0.0.2:8080",
            "evil.example:8080",
            "localhost.evil.example:8080",
            "[::2]:8080",
            "::1:8080",
            "0.0.0.0:8080",
            "127.0.0.1:8080:8080",
        ] {
            assert!(!admitted(host.as_bytes(), 8080), "{host}");
        }
    }
}
