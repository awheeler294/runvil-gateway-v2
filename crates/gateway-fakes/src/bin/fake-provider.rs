//! The fake online provider program; see `gateway_fakes::provider`.

fn main() -> std::process::ExitCode {
    gateway_fakes::provider::main(std::env::args_os().skip(1))
}
