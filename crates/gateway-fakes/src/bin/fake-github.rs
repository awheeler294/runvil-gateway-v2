//! The fake GitHub releases program; see `gateway_fakes::github`.

fn main() -> std::process::ExitCode {
    gateway_fakes::github::main(std::env::args_os().skip(1))
}
