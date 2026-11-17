//! The fake Hugging Face program; see `gateway_fakes::hf`.

fn main() -> std::process::ExitCode {
    gateway_fakes::hf::main(std::env::args_os().skip(1))
}
