# Sprint 23 plan (page structure and state ownership)

## Done: 23.1 (server state ownership)

- STATE-OWNERSHIP.md: the rule, Table A (every `Gate` field, owner, when its
  setting takes effect), Table B (every file the Gateway writes, its one
  writer and lock), and the answer on apply versus switching profiles
  (they never write the same file; no fix needed).
- Check `crates/xtask/src/ownership.rs` (tests in `ownership-tests.rs`): fails
  when a `Gate` field or a writing source file is missing from, or stale in,
  the tables. Runs in `cargo test -p xtask` and `cargo xtask tidy`.
- No Gateway code changed.
- Review fixes: Table B retitled to files written through `safe_write` (other
  areas' files named as outside it); the template file row says no lock and
  names the known race (23.2); the switch row says writes or deletes; the
  check now also counts `use` imports (names, `{}` lists, `as` renames) and
  calls split across lines, and Gate fields of any visibility.
