//! Whether `gateway.json` names another Gateway that is serving now: its
//! `pid` is not this process's, and `GET /health` on its port answers 200.
//! A launch that lost the instance lock waits for this (C-3.5).

use std::fmt;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

/// How long connecting to the published port may take: short, since a
/// Gateway on this computer accepts at once, and a stale file's port must
/// not stretch the 25 ms poll.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(50);
/// How long the health answer may take (Workshop's per-attempt limit,
/// C-2.1).
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// The most of the answer that is read: its status line is all that counts.
const READ_LIMIT: usize = 256;

/// Another Gateway, serving now, as its `gateway.json` names it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Live {
    /// Its port.
    pub(crate) port: u16,
    /// Its key.
    pub(crate) api_key: String,
}

impl fmt::Debug for Live {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Live")
            .field("port", &self.port)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

/// The live Gateway `discovery_file` names, unless it is `own_pid`, or the
/// file is missing, unreadable, has no key, or names a Gateway that does
/// not answer `/health` with 200.
pub(crate) fn live_elsewhere(discovery_file: &Path, own_pid: u32) -> Option<Live> {
    let bytes = fs::read(discovery_file).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let pid = value.get("pid")?.as_u64()?;
    let port = u16::try_from(value.get("port")?.as_u64()?).ok()?;
    let api_key = value.get("api_key")?.as_str()?.to_owned();
    if pid == u64::from(own_pid) || port == 0 {
        return None;
    }
    healthy(port).then_some(Live { port, api_key })
}

/// Whether `GET /health` on `127.0.0.1:port`, sent as Workshop's probe
/// sends it (HTTP/1.0, C-2.2), answers 200.
fn healthy(port: u16) -> bool {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) else {
        return false;
    };
    if stream.set_read_timeout(Some(ANSWER_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(ANSWER_TIMEOUT)).is_err()
    {
        return false;
    }
    let request = format!("GET /health HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut answer = Vec::new();
    let mut chunk = [0u8; READ_LIMIT];
    while answer.len() < READ_LIMIT && !answer.contains(&b'\n') {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => answer.extend_from_slice(&chunk[..read]),
        }
    }
    let status_line = answer
        .split(|&byte| byte == b'\n')
        .next()
        .unwrap_or_default()
        .trim_ascii_end();
    let mut parts = status_line.split(|&byte| byte == b' ');
    parts
        .next()
        .is_some_and(|version| version.starts_with(b"HTTP/1."))
        && parts.next() == Some(b"200")
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::thread;

    use super::healthy;

    /// A one-request server on a free port answering `answer`.
    fn answering(answer: &'static str) -> (u16, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = vec![0u8; 1024];
            let read = stream.read(&mut request).unwrap();
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        (port, server)
    }

    #[test]
    fn a_200_is_healthy_and_the_probe_is_workshops() {
        let (port, server) = answering("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        assert!(healthy(port));
        assert_eq!(
            server.join().unwrap(),
            format!("GET /health HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\r\n")
        );
    }

    #[test]
    fn other_answers_are_not_healthy() {
        for answer in [
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 2000 OK\r\n\r\n",
            "nonsense\r\n\r\n",
        ] {
            let (port, server) = answering(answer);
            assert!(!healthy(port), "{answer}");
            server.join().unwrap();
        }
    }
}
