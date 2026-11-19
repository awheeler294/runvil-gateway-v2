# xtask

The workspace's architecture checks (R-20), run as ordinary tests with
`cargo test -p xtask`; `cargo xtask tidy` prints the same report. The checks:
every crate inherits the workspace lints; only crates on an allowlist
(`gateway`, for the Windows job object) contain `unsafe`; no doctests (`doctest = false` for every library);
no Rust file over 500 lines; `Debug` written only as `fmt::Debug` (outside
`derive`); neither `gateway-conformance` nor `gateway-fakes` depends on
`gateway`, directly or indirectly (read with `cargo tree`); and the ID check
(R-36), which compares the IDs defined in `../gateway-spec` (level-3
headings such as `### S-2.17 ...` in SPEC.md, COMPATIBILITY.md and ENHANCEMENTS.md) with the
test names in the workspace and `not-yet-built.txt`, whose header records the
spec commit it was checked against. A plain line there is an ID with no test
yet, and its ID may not be tested; a line `<ID>  partly built: <what is
missing>` is an ID that has a test but is only partly built, and its ID must
be tested and the line must say what is missing. A partly built line comes
off only when the ID is fully built (the owner's rule). `cargo xtask init-not-yet-built` wrote the
first list and refuses to replace it. It checks the code; it does not build or
run the Gateway.
