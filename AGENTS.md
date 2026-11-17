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

## Spec IDs and `not-yet-built.txt`

- The ID check reads the spec from `../gateway-spec` (a checkout beside this
  repository) and fails if it is missing.
- A test covering a spec ID starts its name with the ID in lower case, `-`
  and `.` written `_` (`c3_4_launch_with_workshop_lock_held`); one test may
  name several (`c3_3_c3_5_...`).
- When a test for an ID is written, remove the ID's line from
  `not-yet-built.txt`. The list only shrinks.
- When the spec checkout moves to a new commit, the check fails until the new
  and changed IDs are reviewed and the commit in the list's header updated.

## Test safety

- Tests use only their own temporary folders (`TestHome` in
  `gateway-conformance`, or a per-test folder in the crate's own tests).
- Test builds of `runvil-gateway` contain the test safeguard: it refuses to
  start unless every folder it would use is inside the temporary folder.
- Never set environment variables on a test process; pass them to the
  started Gateway instead.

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
