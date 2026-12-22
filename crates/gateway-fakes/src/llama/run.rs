//! The fake llama-server program: read the control file, record the start,
//! then print help or a version, or serve.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use super::args::{Args, HELP, Mode};
use super::control::{Control, DEVICES, RunRecord};
use super::server::{Setup, serve};
use super::{CONTROL_FILE, POINTER_FILE, RUNS_FILE, state_dir};
use crate::http::{say, say_err};
use crate::record::{append, read_lines};

/// The Windows crash code of an access violation.
const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// How the program ends.
#[derive(Debug)]
pub enum Ending {
    /// With this exit code.
    Code(ExitCode),
    /// With this full 32-bit exit code, which [`ExitCode`] cannot carry
    /// (a Windows crash code); the program's `main` exits with it.
    Raw(u32),
}

impl From<ExitCode> for Ending {
    fn from(code: ExitCode) -> Self {
        Self::Code(code)
    }
}

/// The code a start told by `start` crashes with when started with
/// `args`, if it does.
fn crash_code(start: &super::control::Start, args: &Args) -> Option<u32> {
    if start.crash_unless_device_none {
        let on_card = args.device.as_deref() != Some("none");
        return on_card.then_some(start.crash_code.unwrap_or(ACCESS_VIOLATION));
    }
    start.crash_code
}

/// How a start told by `start` ends at once when started with `args`, if
/// it does: aborting, refusing an option, or crashing.
fn ends_at_start(start: &super::control::Start, args: &Args) -> Option<Ending> {
    if let Some(line) = &start.abort_at_start {
        say_err(line);
        std::process::abort();
    }
    if let Some(line) = &start.refuse_at_start {
        say_err(line);
        return Some(ExitCode::FAILURE.into());
    }
    if let Some(code) = start.crash_at_start {
        say_err("fake-llama-server: crashing at start, as told");
        return Some(ExitCode::from(code).into());
    }
    let code = crash_code(start, args)?;
    say_err(&format!(
        "fake-llama-server: crashing with code {code:#x}, as told"
    ));
    Some(Ending::Raw(code))
}

/// Of the variables `names`, those set, with their values: only these are
/// ever recorded, never the whole environment, which may hold keys.
fn named_variables(names: &[String]) -> std::collections::BTreeMap<String, String> {
    names
        .iter()
        .filter_map(|name| Some((name.clone(), std::env::var(name).ok()?)))
        .collect()
}

/// The program's entry point; `args` is its command line without its name.
pub(super) fn main(args: impl Iterator<Item = OsString>) -> Ending {
    let command_line: Vec<String> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
    let program = std::env::current_exe().unwrap_or_default();
    let Some(state_dir) = state_dir(&program) else {
        say_err(&format!(
            "fake-llama-server: no {POINTER_FILE} beside {}; refusing to start, so nothing is written beside the program (use gateway_fakes::llama::install or llama_zip)",
            program.display()
        ));
        return ExitCode::from(2).into();
    };
    let control: Control = match crate::read_json_or_default(&state_dir.join(CONTROL_FILE)) {
        Ok(control) => control,
        Err(error) => {
            say_err(&format!("fake-llama-server: {error}"));
            return ExitCode::from(2).into();
        }
    };
    let args = Args::parse(command_line);
    let api_key = std::env::var("LLAMA_API_KEY")
        .ok()
        .filter(|key| !key.is_empty());
    let runs_file = state_dir.join(RUNS_FILE);
    let start = (args.mode == Mode::Serve).then(|| {
        read_lines::<RunRecord>(&runs_file)
            .unwrap_or_default()
            .iter()
            .filter(|run| run.start.is_some())
            .count()
    });
    append(
        &runs_file,
        &RunRecord {
            pid: std::process::id(),
            program,
            start,
            api_key: api_key.clone(),
            args: args.clone(),
            cuda_visible_devices: std::env::var("CUDA_VISIBLE_DEVICES").ok(),
            env: named_variables(&control.record_env),
        },
    );
    let ending = match (args.mode, start) {
        (Mode::Help, _) => {
            say(control.help.as_deref().unwrap_or(HELP));
            ExitCode::SUCCESS
        }
        (Mode::ListDevices, _) => {
            std::thread::sleep(Duration::from_millis(control.list_devices_delay_ms));
            say(control.devices.as_deref().unwrap_or(DEVICES));
            ExitCode::from(control.list_devices_exit_code)
        }
        (Mode::Version, _) => {
            say_err("version: 1 (fake)");
            say_err("built with fake-llama-server, a stand-in for the Gateway's tests");
            ExitCode::from(control.version_exit_code)
        }
        (Mode::Serve, start) => {
            let run = start.unwrap_or_default();
            let behaviour = control.start(run);
            say(&format!(
                "fake-llama-server: start {run}: {}",
                args.argv.join(" ")
            ));
            if let Some(ending) = ends_at_start(&behaviour, &args) {
                return ending;
            }
            if let Some(error) = &control.vendor_error
                && run < error.count
            {
                say_err(&error.line);
                return ExitCode::FAILURE.into();
            }
            if let Some(model) = &args.model
                && !Path::new(model).is_file()
            {
                say_err(&format!("error: failed to open GGUF file '{model}'"));
                return ExitCode::FAILURE.into();
            }
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    say_err(&format!("fake-llama-server: cannot start: {error}"));
                    return ExitCode::FAILURE.into();
                }
            };
            let code = runtime.block_on(serve(Setup {
                args,
                start: behaviour,
                api_key,
                state_dir,
                run,
            }));
            runtime.shutdown_timeout(Duration::from_millis(100));
            ExitCode::from(code)
        }
    };
    ending.into()
}
