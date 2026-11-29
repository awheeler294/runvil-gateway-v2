//! A model server's command line and environment (S-1.7, S-11.3): a split
//! of [`super`] (its file would pass 500 lines).

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::library::hide::public_name;

/// The model server's command line: the fixed start of S-1.7, with
/// `--alias` the model's public name ([`server_name`]), then the load's own
/// `options` ([`crate::llama::options`]).
pub(crate) fn arguments(name: &str, file: &Path, port: u16, options: &[OsString]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-m".into(), file.as_os_str().to_owned()];
    for arg in ["--host", "127.0.0.1", "--port"] {
        args.push(arg.into());
    }
    args.push(port.to_string().into());
    args.push("--alias".into());
    args.push(server_name(name).into());
    args.push("--jinja".into());
    args.push("--no-webui".into());
    args.extend_from_slice(options);
    args
}

/// The name a model server is started with, and that requests to it carry
/// (S-4.2): the model's public name (S-9.9, decision 512), so a reply's
/// `model` never shows where a file found on disk sits.
pub(crate) fn server_name(name: &str) -> String {
    public_name(name)
}

/// The command that starts `program` with `args`: its key only in
/// `LLAMA_API_KEY`, the inherited variables `removed` taken out (S-11.10),
/// then the load's environment `env`, which may replace it or set them
/// again (S-1.7, S-11.6, S-11.23);
/// otherwise the Gateway's environment is inherited. Standard input is
/// closed and both output streams are piped.
pub(crate) fn command(
    program: &Path,
    args: &[OsString],
    key: &str,
    (removed, env): (&[OsString], &[(OsString, OsString)]),
) -> Command {
    let mut command = Command::new(program);
    command.args(args).env("LLAMA_API_KEY", key);
    for name in removed {
        command.env_remove(name);
    }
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
