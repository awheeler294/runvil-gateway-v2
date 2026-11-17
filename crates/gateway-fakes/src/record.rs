//! What the fakes received: one JSON line per request in a record file
//! (`requests.jsonl`), appended before the fake answers, so a test sees a
//! request even when the fake then holds it, fails or crashes.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::FakeError;

/// The record file's name, in the fake's folder.
pub const REQUESTS_FILE: &str = "requests.jsonl";

/// One request a fake received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestRecord {
    /// For the fake llama-server, which start of it received the request
    /// (0 for the first); absent for the other fakes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<usize>,
    /// The port it arrived on.
    pub port: u16,
    /// The method, such as `GET`.
    pub method: String,
    /// The path and query as sent, such as `/api/models/a/b/tree/main?recursive=true`.
    pub target: String,
    /// Every header, names in lower case; repeated headers joined with `, `.
    pub headers: BTreeMap<String, String>,
    /// The body, as text (invalid UTF-8 replaced).
    pub body: String,
}

impl RequestRecord {
    /// The path without the query.
    #[must_use]
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }

    /// A header's value, by its name in any letter case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// The body read as JSON, when it is JSON.
    #[must_use]
    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_str(&self.body).ok()
    }
}

/// Appends `value` as one JSON line to `path`. Failures are ignored: a fake
/// keeps answering even when it cannot record.
pub(crate) fn append(path: &Path, value: &impl Serialize) {
    let Ok(mut line) = serde_json::to_vec(value) else {
        return;
    };
    line.push(b'\n');
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(&line);
    }
}

/// Reads every complete line of the record file at `path` (a missing file
/// has none). A last line still being written is left out.
///
/// # Errors
///
/// When the file cannot be read, or a complete line is not the record
/// expected.
pub fn read_lines<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, FakeError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(FakeError::Io {
                action: "read",
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let complete = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(&[][..], |end| &bytes[..end]);
    complete
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice(line).map_err(|source| FakeError::Json {
                path: path.to_path_buf(),
                source,
            })
        })
        .collect()
}

/// Every request recorded in the folder `dir` (its `requests.jsonl`).
///
/// # Errors
///
/// As [`read_lines`].
pub fn requests(dir: &Path) -> Result<Vec<RequestRecord>, FakeError> {
    read_lines(&dir.join(REQUESTS_FILE))
}

#[cfg(test)]
mod tests {
    use super::{RequestRecord, append, read_lines};
    use crate::TestDir;

    #[test]
    fn records_skip_a_line_still_being_written() {
        let dir = TestDir::new("records").unwrap();
        let path = dir.join("r.jsonl");
        append(&path, &1);
        append(&path, &2);
        let mut text = std::fs::read(&path).unwrap();
        text.extend_from_slice(b"3");
        std::fs::write(&path, text).unwrap();
        assert_eq!(read_lines::<u32>(&path).unwrap(), vec![1, 2]);
        assert!(read_lines::<u32>(&dir.join("missing")).unwrap().is_empty());
        dir.remove().unwrap();
    }

    #[test]
    fn records_give_path_and_headers() {
        let record = RequestRecord {
            run: None,
            port: 1,
            method: "GET".to_owned(),
            target: "/a/b?c=d".to_owned(),
            headers: [("range".to_owned(), "bytes=1-".to_owned())].into(),
            body: "{\"x\":1}".to_owned(),
        };
        assert_eq!(record.path(), "/a/b");
        assert_eq!(record.header("Range"), Some("bytes=1-"));
        assert_eq!(record.json().unwrap()["x"], 1);
    }
}
