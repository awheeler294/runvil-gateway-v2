# Rules for contributors

The binding rules for every session are in [CLAUDE.md](CLAUDE.md); the plan
is [PLAN.md](PLAN.md).

## Checks before a change is done

Run each of these from the repository root, one at a time. All must pass
before every push (there is no CI for the MVP):

```sh
cargo nextest run --locked --workspace --all-features
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --all-features
cargo fmt --all --check
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
cargo deny check
cargo test -p xtask
```

`cargo xtask tidy` prints the architecture-check report.

## Git hooks

Turn the hooks on once per clone:

```sh
git config core.hooksPath .githooks
```

`pre-commit` runs the formatting check; `pre-push` runs the rest of the list
above.

## The two test suites

- The fast suite is `cargo nextest run` (the default profile). It needs no
  graphics card, no model and no network.
- The real-model suite is `cargo nextest run --profile real`. It runs only
  tests inside a module named `real` (full names contain `real::`), one test
  at a time, and its tests are skipped unless their `RUNVIL_GATEWAY_TEST_*`
  variables are set. The fast suite leaves them out.
- **Never run the fast suite and the real-model suite at the same time.** Run
  the fast suite, wait for it to finish, then run the real-model suite.
  Together they load a 16 GB laptop enough to make timing-sensitive steps
  fail.

## Code rules

- Lints are set once in the root `Cargo.toml`; every crate has
  `[lints] workspace = true`. Silence a lint only with
  `#[expect(..., reason = "...")]`, never `allow`.
- No `unwrap`, `expect`, `panic!`, `todo!` or `exit` outside tests and
  `main`. No Rust file over 500 lines.
- Every public item has a doc comment; every crate has a `README.md`.
- Every library, direct and indirect, uses one of the licenses in
  `deny.toml`.
