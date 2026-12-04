//! Pieces the fakes' web servers share: reading and recording a request,
//! simple answers, serving a file with ranges, drops and slow transfer, and
//! running a web fake as a program.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::Response;

use crate::record::{REQUESTS_FILE, RequestRecord, append};
use crate::rule::Rule;

/// The largest request body a fake reads.
const BODY_LIMIT: usize = 16 * 1024 * 1024;

/// Writes a line to standard output, ignoring failures: whoever started the
/// fake may have closed it.
pub(crate) fn say(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Writes a line to standard error, ignoring failures.
pub(crate) fn say_err(line: &str) {
    let mut out = io::stderr().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// A request read in full.
#[derive(Debug)]
pub(crate) struct Received {
    /// The method, such as `GET`.
    pub(crate) method: String,
    /// The path, without the query.
    pub(crate) path: String,
    /// The query, without the `?`; empty when there is none.
    pub(crate) query: String,
    /// The headers.
    pub(crate) headers: HeaderMap,
    /// The body.
    pub(crate) body: Bytes,
}

impl Received {
    /// Reads `request` in full.
    pub(crate) async fn read(request: Request) -> Self {
        let (parts, body) = request.into_parts();
        let body = axum::body::to_bytes(body, BODY_LIMIT)
            .await
            .unwrap_or_default();
        Self {
            method: parts.method.as_str().to_owned(),
            path: parts.uri.path().to_owned(),
            query: parts.uri.query().unwrap_or_default().to_owned(),
            headers: parts.headers,
            body,
        }
    }

    /// A header's value as text.
    pub(crate) fn header(&self, name: HeaderName) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The value of the query parameter `name`, if given.
    pub(crate) fn query_value(&self, name: &str) -> Option<&str> {
        self.query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    }

    /// Appends the request to the record file in `dir`.
    pub(crate) fn record(&self, dir: &Path, port: u16, run: Option<usize>) {
        let mut headers: BTreeMap<String, String> = BTreeMap::new();
        for (name, value) in &self.headers {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            headers
                .entry(name.as_str().to_owned())
                .and_modify(|joined| {
                    joined.push_str(", ");
                    joined.push_str(&value);
                })
                .or_insert(value);
        }
        let target = if self.query.is_empty() {
            self.path.clone()
        } else {
            format!("{}?{}", self.path, self.query)
        };
        let record = RequestRecord {
            run,
            port,
            method: self.method.clone(),
            target,
            headers,
            body: String::from_utf8_lossy(&self.body).into_owned(),
        };
        append(&dir.join(REQUESTS_FILE), &record);
    }
}

/// Decodes `%XX` escapes in one path part.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// An answer with `status`, the given headers and `body`.
pub(crate) fn answer(status: u16, headers: &[(&str, &str)], body: impl Into<Body>) -> Response {
    let mut response = Response::new(body.into());
    *response.status_mut() =
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            response.headers_mut().append(name, value);
        }
    }
    response
}

/// How many vectors an embeddings request's `input` asks for: a text, or a
/// list of numbers (one item of tokens), is one; any other list, one for
/// each element.
pub(crate) fn embedding_items(input: &serde_json::Value) -> usize {
    match input {
        serde_json::Value::Array(items) if items.iter().all(serde_json::Value::is_number) => 1,
        serde_json::Value::Array(items) => items.len(),
        _ => 1,
    }
}

/// A JSON answer.
pub(crate) fn json(status: u16, value: &serde_json::Value) -> Response {
    answer(
        status,
        &[("content-type", "application/json; charset=utf-8")],
        value.to_string(),
    )
}

/// The answer a [`Rule`] chose.
pub(crate) fn rule_answer(rule: &Rule) -> Response {
    let headers: Vec<(&str, &str)> = rule
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    answer(rule.status, &headers, rule.body.clone())
}

/// The answer a [`Rule`] chose, its body sent in pieces with no
/// `Content-Length`.
pub(crate) fn unsized_answer(rule: &Rule) -> Response {
    let headers: Vec<(&str, &str)> = rule
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let body = paced_body(Bytes::from(rule.body.clone()), None, None);
    answer(rule.status, &headers, body)
}

/// What a `Range` header asks for, for a file of a given length.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Range {
    /// The whole file (no range, or one this server does not handle).
    Whole,
    /// The bytes from `start` to `end`, both included.
    Part {
        /// The first byte.
        start: u64,
        /// The last byte.
        end: u64,
    },
    /// A range that starts past the end.
    Unsatisfiable,
}

/// Reads a `Range` header (`bytes=N-`, `bytes=N-M` or `bytes=-N`).
pub(crate) fn parse_range(value: Option<&str>, len: u64) -> Range {
    let Some(spec) = value.and_then(|value| value.trim().strip_prefix("bytes=")) else {
        return Range::Whole;
    };
    let Some((first, last)) = spec.split_once('-') else {
        return Range::Whole;
    };
    if spec.contains(',') {
        return Range::Whole;
    }
    let (first, last) = (first.trim(), last.trim());
    if first.is_empty() {
        return match last.parse::<u64>() {
            Ok(0) => Range::Unsatisfiable,
            Ok(_) if len == 0 => Range::Unsatisfiable,
            Ok(count) => Range::Part {
                start: len.saturating_sub(count),
                end: len - 1,
            },
            Err(_) => Range::Whole,
        };
    }
    let Ok(start) = first.parse::<u64>() else {
        return Range::Whole;
    };
    if start >= len {
        return Range::Unsatisfiable;
    }
    let end = if last.is_empty() {
        len - 1
    } else {
        match last.parse::<u64>() {
            Ok(end) if end >= start => end.min(len - 1),
            _ => return Range::Whole,
        }
    };
    Range::Part { start, end }
}

/// How to serve one file's bytes.
#[derive(Debug, Default)]
pub(crate) struct Transfer<'a> {
    /// The whole file.
    pub(crate) data: Bytes,
    /// Headers to add, such as `ETag`.
    pub(crate) headers: Vec<(&'a str, String)>,
    /// The request's `Range` header.
    pub(crate) range: Option<&'a str>,
    /// Answer 200 with the whole file whatever the range asks.
    pub(crate) ignore_range: bool,
    /// Answer only the headers (a `HEAD` request).
    pub(crate) head: bool,
    /// Break the connection after sending this many bytes of the body.
    pub(crate) drop_after: Option<u64>,
    /// Send at about this many bytes a second.
    pub(crate) bytes_per_second: Option<u64>,
}

/// The answer for a [`Transfer`].
pub(crate) fn transfer(transfer: &Transfer<'_>) -> Response {
    let len = transfer.data.len() as u64;
    let range = if transfer.ignore_range {
        Range::Whole
    } else {
        parse_range(transfer.range, len)
    };
    let (status, start, end) = match range {
        Range::Whole => (200, 0, len),
        Range::Part { start, end } => (206, start, end + 1),
        Range::Unsatisfiable => {
            let content_range = format!("bytes */{len}");
            return answer(416, &[("content-range", &content_range)], Body::empty());
        }
    };
    let length = (end - start).to_string();
    let content_range = format!("bytes {start}-{}/{len}", end.saturating_sub(1));
    let mut headers: Vec<(&str, &str)> = vec![
        ("content-type", "application/octet-stream"),
        ("accept-ranges", "bytes"),
        ("content-length", &length),
    ];
    if status == 206 {
        headers.push(("content-range", &content_range));
    }
    headers.extend(transfer.headers.iter().map(|(n, v)| (*n, v.as_str())));
    if transfer.head {
        return answer(status, &headers, Body::empty());
    }
    let slice = transfer.data.slice(
        usize::try_from(start).unwrap_or(usize::MAX)..usize::try_from(end).unwrap_or(usize::MAX),
    );
    let body = paced_body(slice, transfer.drop_after, transfer.bytes_per_second);
    answer(status, &headers, body)
}

/// A body sending `data` in pieces, slowly when `bytes_per_second` is set,
/// breaking the connection after `drop_after` bytes when that is set and
/// less than the whole.
fn paced_body(data: Bytes, drop_after: Option<u64>, bytes_per_second: Option<u64>) -> Body {
    let len = data.len();
    let drop_at = drop_after
        .and_then(|limit| usize::try_from(limit).ok())
        .filter(|limit| *limit < len);
    let piece = bytes_per_second.map_or(16 * 1024, |rate| {
        usize::try_from((rate / 10).max(1)).unwrap_or(16 * 1024)
    });
    let pause = bytes_per_second.map(|_| Duration::from_millis(100));
    let stream = futures_util::stream::unfold(Some(0usize), move |sent| {
        let data = data.clone();
        async move {
            let sent = sent?;
            if drop_at.is_some_and(|limit| sent >= limit) {
                // Let what was sent go out before the connection breaks.
                tokio::time::sleep(Duration::from_millis(100)).await;
                let error = io::Error::new(io::ErrorKind::ConnectionAborted, "dropped as told");
                return Some((Err(error), None));
            }
            if sent >= len {
                return None;
            }
            if let Some(pause) = pause {
                tokio::time::sleep(pause).await;
            }
            let end = (sent + piece).min(len).min(drop_at.unwrap_or(len));
            Some((Ok::<Bytes, io::Error>(data.slice(sent..end)), Some(end)))
        }
    });
    Body::from_stream(stream)
}

/// The command line of a web fake: `--root <folder> [--port <port>]`.
#[derive(Debug)]
pub(crate) struct WebArgs {
    /// The folder it serves from and records into.
    pub(crate) root: PathBuf,
    /// The port to listen on; 0 lets the system choose.
    pub(crate) port: u16,
    /// The port of the second address, the file host downloads can be
    /// redirected to (always chosen by the system).
    pub(crate) file_port: u16,
}

fn web_args(mut args: impl Iterator<Item = OsString>) -> Result<WebArgs, String> {
    let mut root = None;
    let mut port = 0;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--root") => root = args.next().map(PathBuf::from),
            Some("--port") => {
                port = args
                    .next()
                    .and_then(|value| value.to_str()?.parse().ok())
                    .ok_or("--port needs a number")?;
            }
            _ => return Err(format!("unknown argument {}", arg.to_string_lossy())),
        }
    }
    let root = root.ok_or("--root <folder> is required")?;
    Ok(WebArgs {
        root,
        port,
        file_port: 0,
    })
}

/// Runs a web fake: reads its command line, listens on `127.0.0.1`, prints
/// `listening on http://127.0.0.1:<port>` as its first line of standard
/// output, and serves the routers `app` makes until its standard input
/// ends (so it never outlives whoever started it): the first on that port,
/// the second, the file host downloads may be redirected to, on another
/// port of `127.0.0.1`.
pub(crate) fn run_web(
    name: &str,
    args: impl Iterator<Item = OsString>,
    app: impl FnOnce(WebArgs) -> (axum::Router, axum::Router),
) -> ExitCode {
    let args = match web_args(args) {
        Ok(args) => args,
        Err(problem) => {
            say_err(&format!("{name}: {problem}"));
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            say_err(&format!("{name}: cannot start: {error}"));
            return ExitCode::FAILURE;
        }
    };
    let served = runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", args.port)).await?;
        let port = listener.local_addr()?.port();
        let files = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let file_port = files.local_addr()?.port();
        say(&format!("listening on http://127.0.0.1:{port}"));
        let (app, file_app) = app(WebArgs {
            port,
            file_port,
            ..args
        });
        let (closed_tx, closed_rx) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let _ = io::stdin().lock().read_to_end(&mut Vec::new());
            let _ = closed_tx.send(());
        });
        tokio::select! {
            served = axum::serve(listener, app) => served,
            served = axum::serve(files, file_app) => served,
            _ = closed_rx => Ok(()),
        }
    });
    runtime.shutdown_timeout(Duration::from_millis(200));
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say_err(&format!("{name}: {error}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Range, parse_range, percent_decode};

    #[test]
    fn ranges_are_read() {
        assert_eq!(parse_range(None, 10), Range::Whole);
        assert_eq!(
            parse_range(Some("bytes=4-"), 10),
            Range::Part { start: 4, end: 9 }
        );
        assert_eq!(
            parse_range(Some("bytes=2-3"), 10),
            Range::Part { start: 2, end: 3 }
        );
        assert_eq!(
            parse_range(Some("bytes=2-99"), 10),
            Range::Part { start: 2, end: 9 }
        );
        assert_eq!(
            parse_range(Some("bytes=-3"), 10),
            Range::Part { start: 7, end: 9 }
        );
        assert_eq!(parse_range(Some("bytes=10-"), 10), Range::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=5-2"), 10), Range::Whole);
        assert_eq!(parse_range(Some("bytes=1-2,4-5"), 10), Range::Whole);
        assert_eq!(parse_range(Some("items=1-2"), 10), Range::Whole);
    }

    #[test]
    fn percent_escapes_are_decoded() {
        assert_eq!(percent_decode("a%2Fb%20c"), "a/b c");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
