//! The fake graphics tool program; see `gateway_fakes::gpu_tool`.

fn main() -> std::process::ExitCode {
    gateway_fakes::gpu_tool::main(std::env::args_os().skip(1))
}
