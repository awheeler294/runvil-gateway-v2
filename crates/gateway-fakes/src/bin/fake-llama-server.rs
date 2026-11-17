//! The fake llama-server program; see `gateway_fakes::llama`.

fn main() -> std::process::ExitCode {
    gateway_fakes::llama::main(std::env::args_os().skip(1))
}
