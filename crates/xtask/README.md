# xtask

The workspace's architecture checks, run as ordinary tests with
`cargo test -p xtask`; `cargo xtask tidy` prints the same report. Milestone
0.2 adds the checks (no Rust file over 500 lines, the outside-only rule, and
the ID check against the spec); for now it has a placeholder. It checks the
code and does not build or run the Gateway.
