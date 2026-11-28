//! The stand-in for Cloudflare's cloudflared program; see `gateway_fakes::cloudflared`.

fn main() -> std::process::ExitCode {
    gateway_fakes::cloudflared::main(std::env::args_os().skip(1))
}
