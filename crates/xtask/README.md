# xtask

The workspace's architecture checks (R-20), run as ordinary tests with
`cargo test -p xtask`; `cargo xtask tidy` prints the same report. The checks:
every crate inherits the workspace lints; only crates on an allowlist (empty
for now) contain `unsafe`; no doctests (`doctest = false` for every library);
no Rust file over 500 lines; `Debug` written only as `fmt::Debug` (outside
`derive`); neither `gateway-conformance` nor `gateway-fakes` depends on
`gateway`, directly or indirectly (read with `cargo tree`); and the ID check
(R-36), which compares the IDs defined in `../gateway-spec` (level-3
headings such as `### S-2.17 ...` in SPEC.md, COMPATIBILITY.md and ENHANCEMENTS.md) with the
test names in the workspace and `not-yet-built.txt`, whose header records the
spec commit it was checked against. `cargo xtask init-not-yet-built` wrote the
first list and refuses to replace it. It checks the code; it does not build or
run the Gateway.
