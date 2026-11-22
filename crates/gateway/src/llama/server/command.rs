//! A model server's command line and environment (S-1.7, S-11.3): a split
//! of [`super`] (its file would pass 500 lines).

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

/// The model server's command line: the fixed start of S-1.7, then the
/// load's own `options` ([`crate::llama::options`]).
pub(crate) fn arguments(name: &str, file: &Path, port: u16, options: &[OsString]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-m".into(), file.as_os_str().to_owned()];
    for arg in ["--host", "127.0.0.1", "--port"] {
        args.push(arg.into());
    }
    args.push(port.to_string().into());
    args.push("--alias".into());
    args.push(name.into());
    args.push("--jinja".into());
    args.push("--no-webui".into());
    args.extend_from_slice(options);
    args
}

/// The command that starts `program` with `args`: its key only in
/// `LLAMA_API_KEY`, then the load's environment `env` (S-1.7, S-11.6);
/// otherwise the Gateway's environment is inherited. Standard input is
/// closed and both output streams are piped.
pub(crate) fn command(
    program: &Path,
    args: &[OsString],
    key: &str,
    env: &[(OsString, OsString)],
) -> Command {
    let mut command = Command::new(program);
    command.args(args).env("LLAMA_API_KEY", key);
    for (name, value) in env {
        command.env(name, value);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

#[cfg(test)]
#[path = "command-tests.rs"]
mod tests;
