//! A model server's output (S-1.12): its log file, the last lines kept in
//! memory for error messages, and a count of lines for load progress
//! (S-1.11).
//!
//! The log file is `llama-<safe name>-<port>.log` in the model server logs
//! folder (`<home>/.runvil/gateway-v2/logs` in the MVP, PLAN.md). Its first
//! line is `# <program> <arguments>`; every line of standard output and
//! standard error follows, with trailing carriage returns and line feeds
//! removed and invalid UTF-8 replaced. Both streams are read continuously,
//! each on a thread of its own, so a model server that writes a lot never
//! blocks.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufRead as _, BufReader, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

/// How many lines are kept in memory (S-1.12).
const KEPT: usize = 200;

/// How many lines a load error quotes (S-1.10, S-1.11).
pub(crate) const QUOTED: usize = 20;

/// `<safe name>`: `name` with every character other than ASCII letters,
/// digits, `-` and `.` replaced by `_` (S-1.12).
pub(crate) fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The log file of a model server for `name` on `port` in `folder`.
pub(crate) fn log_path(folder: &Path, name: &str, port: u16) -> PathBuf {
    folder.join(format!("llama-{}-{port}.log", safe_name(name)))
}

/// What has been read so far; clones share it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Output(Arc<Mutex<Inner>>);

#[derive(Debug, Default)]
struct Inner {
    /// The last [`KEPT`] lines.
    lines: VecDeque<String>,
    /// Every line read so far.
    count: u64,
    /// The log file, when it could be opened.
    file: Option<File>,
}

impl Output {
    /// Opens the log file at `path` (making its folder, emptying a file of
    /// the same name) and writes its first line, `# <command line>`. A
    /// failure is logged; the output is then kept in memory only.
    pub(crate) fn create(path: &Path, command_line: &str) -> Self {
        let opened = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| File::create(path))
            .and_then(|mut file| {
                writeln!(file, "# {command_line}")?;
                Ok(file)
            });
        let file = match opened {
            Ok(file) => Some(file),
            Err(error) => {
                tracing::warn!(
                    "cannot write the model server log {}: {error}",
                    path.display()
                );
                None
            }
        };
        Self(Arc::new(Mutex::new(Inner {
            file,
            ..Inner::default()
        })))
    }

    /// Reads `stream` line by line on a thread of its own until it ends.
    pub(crate) fn read(&self, stream: impl Read + Send + 'static) {
        let output = self.clone();
        let started = thread::Builder::new()
            .name("llama-output".to_owned())
            .spawn(move || {
                let mut reader = BufReader::new(stream);
                let mut bytes = Vec::new();
                loop {
                    bytes.clear();
                    match reader.read_until(b'\n', &mut bytes) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => output.add(&String::from_utf8_lossy(&bytes)),
                    }
                }
            });
        if let Err(error) = started {
            tracing::warn!("cannot read a model server's output: {error}");
        }
    }

    /// Adds one line as read.
    pub(crate) fn add(&self, line: &str) {
        let line = line.trim_end_matches(['\r', '\n']);
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = &mut inner.file {
            let _ = writeln!(file, "{line}");
        }
        if inner.lines.len() == KEPT {
            inner.lines.pop_front();
        }
        inner.lines.push_back(line.to_owned());
        inner.count += 1;
    }

    /// How many lines have been read so far.
    pub(crate) fn count(&self) -> u64 {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).count
    }

    /// The last `n` lines, oldest first.
    pub(crate) fn last(&self, n: usize) -> Vec<String> {
        let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let skip = inner.lines.len().saturating_sub(n);
        inner.lines.iter().skip(skip).cloned().collect()
    }

    /// `message`, then `Last output:` and the last [`QUOTED`] lines, one per
    /// line (S-1.10, S-1.11).
    pub(crate) fn quoted(&self, message: &str) -> String {
        let mut text = format!("{message} Last output:");
        for line in self.last(QUOTED) {
            text.push('\n');
            text.push_str(&line);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Output, log_path, safe_name};
    use crate::llama::scratch::Scratch;

    #[test]
    fn s1_12_the_log_file_is_named_from_the_safe_name_and_port() {
        assert_eq!(
            safe_name("Qwen/Qwen3-4B-GGUF:Q4_K_M"),
            "Qwen_Qwen3-4B-GGUF_Q4_K_M"
        );
        assert_eq!(safe_name("a b.c-é"), "a_b.c-_");
        let folder = std::path::Path::new("logs");
        assert_eq!(
            log_path(folder, "m:x", 8123),
            folder.join("llama-m_x-8123.log")
        );
    }

    #[test]
    fn s1_12_the_log_starts_with_the_command_line_and_keeps_the_last_200_lines() {
        let scratch = Scratch::new("output");
        let path = scratch.path().join("logs").join("llama-m-1.log");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "left from an earlier start\n").unwrap();
        let output = Output::create(&path, "C:/llama-server.exe -m m.gguf");
        for n in 0..250 {
            output.add(&format!("line {n}\r\n"));
        }
        output.read(&b"bytes \xff here\nlast"[..]);
        let started = std::time::Instant::now();
        while output.count() < 252 {
            assert!(started.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# C:/llama-server.exe -m m.gguf\nline 0\nline 1\n"));
        assert!(!text.contains("earlier"));
        assert!(!text.contains('\r'));
        assert!(text.ends_with("bytes \u{fffd} here\nlast\n"), "{text}");
        assert_eq!(output.last(2), ["bytes \u{fffd} here", "last"]);
        assert_eq!(output.last(1000).len(), 200);
        let quoted = output.quoted("it failed.");
        assert!(
            quoted.starts_with("it failed. Last output:\nline 232\n"),
            "{quoted}"
        );
        assert_eq!(quoted.lines().count(), 21);
    }
}
