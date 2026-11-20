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

/// The program's entry point; `args` is its command line without its name.
pub(super) fn main(args: impl Iterator<Item = OsString>) -> ExitCode {
    let command_line: Vec<String> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
    let program = std::env::current_exe().unwrap_or_default();
    let Some(state_dir) = state_dir(&program) else {
        say_err(&format!(
            "fake-llama-server: no {POINTER_FILE} beside {}; refusing to start, so nothing is written beside the program (use gateway_fakes::llama::install or llama_zip)",
            program.display()
        ));
        return ExitCode::from(2);
    };
    let control: Control = match crate::read_json_or_default(&state_dir.join(CONTROL_FILE)) {
        Ok(control) => control,
        Err(error) => {
            say_err(&format!("fake-llama-server: {error}"));
            return ExitCode::from(2);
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
        },
    );
    match (args.mode, start) {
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
            if let Some(code) = behaviour.crash_at_start {
                say_err("fake-llama-server: crashing at start, as told");
                return ExitCode::from(code);
            }
            if let Some(model) = &args.model
                && !Path::new(model).is_file()
            {
                say_err(&format!("error: failed to open GGUF file '{model}'"));
                return ExitCode::FAILURE;
            }
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    say_err(&format!("fake-llama-server: cannot start: {error}"));
                    return ExitCode::FAILURE;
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
    }
}
