//! A raw HTTP/1 client over a plain socket, like Workshop's discovery code
//! (C-2.2): requests are written byte for byte, and each response must be
//! framed by `Content-Length`, never chunked, with a head of at most 16 KiB
//! and a body of at most 64 KiB.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use crate::HarnessError;

/// The largest response head Workshop reads (C-2.2).
pub const HEAD_LIMIT: usize = 16 * 1024;
/// The largest response body Workshop reads (C-2.2).
pub const BODY_LIMIT: usize = 64 * 1024;

/// How long a read or write may take before the test fails.
const IO_TIMEOUT: Duration = Duration::from_secs(10);

/// One response, as read from the socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawResponse {
    /// The status line, such as `HTTP/1.1 200 OK`.
    pub status_line: String,
    /// The status code.
    pub status: u16,
    /// The headers, names in lower case, in order.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl RawResponse {
    /// The first header named `name` (any letter case).
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The body as text.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body as JSON.
    ///
    /// # Errors
    ///
    /// When the body is not JSON.
    pub fn json(&self) -> Result<serde_json::Value, HarnessError> {
        serde_json::from_slice(&self.body).map_err(|error| {
            HarnessError::Protocol(format!("the body is not JSON ({error}): {}", self.text()))
        })
    }
}

/// One TCP connection to `127.0.0.1:<port>`.
#[derive(Debug)]
pub struct RawConnection {
    stream: TcpStream,
    /// Bytes read past the end of the last response.
    pending: Vec<u8>,
}

impl RawConnection {
    /// Connects to `127.0.0.1:port`.
    ///
    /// # Errors
    ///
    /// When the connection fails.
    pub fn open(port: u16) -> Result<Self, HarnessError> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let io = |source| HarnessError::Io {
            action: "connect to",
            path: address.to_string().into(),
            source,
        };
        let stream = TcpStream::connect_timeout(&address, IO_TIMEOUT).map_err(io)?;
        stream.set_read_timeout(Some(IO_TIMEOUT)).map_err(io)?;
        stream.set_write_timeout(Some(IO_TIMEOUT)).map_err(io)?;
        Ok(Self {
            stream,
            pending: Vec::new(),
        })
    }

    /// Writes `request` as it is.
    ///
    /// # Errors
    ///
    /// When the write fails.
    pub fn send(&mut self, request: &str) -> Result<(), HarnessError> {
        self.stream
            .write_all(request.as_bytes())
            .map_err(|source| HarnessError::Io {
                action: "send a request to",
                path: "the Gateway".into(),
                source,
            })
    }

    /// Reads more bytes into `pending`; `false` at the end of the stream.
    fn fill(&mut self) -> Result<bool, HarnessError> {
        let mut chunk = [0u8; 4096];
        let read = self
            .stream
            .read(&mut chunk)
            .map_err(|source| HarnessError::Io {
                action: "read a response from",
                path: "the Gateway".into(),
                source,
            })?;
        self.pending.extend_from_slice(&chunk[..read]);
        Ok(read > 0)
    }

    /// Reads one response, which must be framed by `Content-Length`.
    ///
    /// # Errors
    ///
    /// When the connection ends early, or the response breaks C-2.2's
    /// framing rules.
    pub fn read_response(&mut self) -> Result<RawResponse, HarnessError> {
        let head_end = loop {
            if let Some(end) = self.pending.windows(4).position(|w| w == b"\r\n\r\n") {
                break end;
            }
            if self.pending.len() > HEAD_LIMIT {
                return Err(protocol("the response head is over 16 KiB"));
            }
            if !self.fill()? {
                return Err(protocol("the connection ended before a response head"));
            }
        };
        if head_end + 4 > HEAD_LIMIT {
            return Err(protocol("the response head is over 16 KiB"));
        }
        let head = String::from_utf8_lossy(&self.pending[..head_end]).into_owned();
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap_or_default().to_owned();
        let status = status_line
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .ok_or_else(|| protocol(&format!("bad status line {status_line:?}")))?;
        let headers: Vec<(String, String)> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        if headers.iter().any(|(name, _)| name == "transfer-encoding") {
            return Err(protocol("the response uses Transfer-Encoding"));
        }
        let length: usize = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse().ok())
            .ok_or_else(|| protocol(&format!("no Content-Length in {head:?}")))?;
        if length > BODY_LIMIT {
            return Err(protocol("the response body is over 64 KiB"));
        }
        self.pending.drain(..head_end + 4);
        while self.pending.len() < length {
            if !self.fill()? {
                return Err(protocol("the connection ended inside the body"));
            }
        }
        let body: Vec<u8> = self.pending.drain(..length).collect();
        Ok(RawResponse {
            status_line,
            status,
            headers,
            body,
        })
    }

    /// Whether the Gateway closed the connection with nothing more to read.
    ///
    /// # Errors
    ///
    /// When reading fails other than by the connection ending.
    pub fn is_closed(&mut self) -> Result<bool, HarnessError> {
        Ok(self.pending.is_empty() && !self.fill()?)
    }
}

fn protocol(what: &str) -> HarnessError {
    HarnessError::Protocol(what.to_owned())
}

/// Sends `text` on a new connection, as it is, and reads one response.
///
/// # Errors
///
/// As [`RawConnection::open`] and [`RawConnection::read_response`].
pub fn exchange(port: u16, text: &str) -> Result<RawResponse, HarnessError> {
    let mut connection = RawConnection::open(port)?;
    connection.send(text)?;
    connection.read_response()
}

/// Sends one `HTTP/1.1` request with `Connection: close` and `Host:
/// 127.0.0.1:<port>`, plus `headers` (each `Name: value`), and reads the
/// response.
///
/// # Errors
///
/// As [`RawConnection::open`] and [`RawConnection::read_response`].
pub fn request(
    port: u16,
    method: &str,
    path: &str,
    headers: &[&str],
) -> Result<RawResponse, HarnessError> {
    let mut connection = RawConnection::open(port)?;
    let mut text =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for header in headers {
        text.push_str(header);
        text.push_str("\r\n");
    }
    text.push_str("\r\n");
    connection.send(&text)?;
    connection.read_response()
}
