//! Reading an event stream's text (C-4.2): splitting it into its events,
//! each ended by a blank line (`\n\n` or `\r\n\r\n`), and reading an
//! event's data or whether it is a comment.

/// Splits bytes into events.
#[derive(Debug, Default)]
pub(super) struct Splitter {
    pending: Vec<u8>,
}

impl Splitter {
    /// Adds `bytes`; the events now whole, each with its blank line.
    pub(super) fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.pending.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(end) = boundary(&self.pending) {
            events.push(self.pending.drain(..end).collect());
        }
        events
    }

    /// Whether nothing is held.
    pub(super) fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Takes what is held.
    pub(super) fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }
}

/// Where the first event in `bytes` ends, its blank line included.
fn boundary(bytes: &[u8]) -> Option<usize> {
    let find = |needle: &[u8]| {
        bytes
            .windows(needle.len())
            .position(|window| window == needle)
            .map(|at| at + needle.len())
    };
    match (find(b"\n\n"), find(b"\r\n\r\n")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Whether `event` is a comment: every line that is not blank starts with
/// `:`, and there is at least one.
pub(super) fn comment(event: &[u8]) -> bool {
    let text = String::from_utf8_lossy(event);
    let mut lines = text.lines().filter(|line| !line.is_empty()).peekable();
    lines.peek().is_some() && lines.all(|line| line.starts_with(':'))
}

/// The data of `event`: its `data:` lines' values joined by line breaks;
/// `None` when it has none.
pub(super) fn data(event: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(event);
    let lines: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|value| value.strip_prefix(' ').unwrap_or(value))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}
