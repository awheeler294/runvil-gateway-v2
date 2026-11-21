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

Then the page's checks (`web/`, PLAN-MVP2.md milestone 4.2), also one at a
time, from the repository root:

```sh
(cd web && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm ci)
(cd web && npm run typecheck)
(cd web && npm run test:unit)
cargo xtask web-check
```

**The browser tests (`npm test`) are switched off** (the owner's order,
2026-11-19; KNOWN-PROBLEMS.md): starting Chrome with a fresh profile made
failed Windows sign-ins and locked the account. `web/playwright.config.ts`
refuses to run unless the owner starts one run with
`node test.ts --owner-approved` (that run's own random token, which the
config checks against the mark `test.ts` writes and removes, so
`npx playwright test` and a variable set or left in a window never count;
the real Hugging Face test needs `--real-hf` on the same line;
`web/tests/harness/switch.ts`), refuses UI mode, debug, headed and
`PWDEBUG` and more than one worker even then, and the pre-push hook
runs them last (the owner's order, 2026-11-21). Full runs may run as needed, one Chrome per run with
the alarm on (the owner's order, 2026-11-21); nothing else may start
Chrome. **Never run
any other Playwright command** (`npx playwright codegen`, `open`, `cr`,
`ff`, `wk`, `screenshot`, `pdf`, `show-report`, `show-trace`, `install`
and the like): they start a browser or server without the config, so the
switch and the guard do not apply. The npm scripts expose none of them. A run
starts Chrome once, on one profile prepared in global setup and shared by
every test, and goes on past failing tests: Chrome is started by global
setup in the runner, and each worker, a new one after a failure included,
only connects to it (`web/tests/harness/global-setup.ts`,
`chrome-profile.ts`, `fixtures.ts`). After Chrome closes, the run's
teardown judges the profile; on any doubt (Chrome cut off,
`Local State` missing or unreadable, an answer other than ours or what
Chrome writes when it skips the check) it writes `web/CHROME-ALARM.txt`,
which stops every later run. `web/CHROME-RUN-UNCHECKED.txt` is there while
a run has not finished its checks, so a run cut off also stops the next.
The profile cannot prove that Chrome made no failed sign-in; only the
owner's look at Windows' Security log (Event 4625) can. Never delete either
file without the owner's OK.

- `npm run test:unit` runs the Node tests (`web/tests/**/*.test.ts`, and
  `web/src/**/<name>.test.ts` beside the page's `<name>.ts`) with Node's
  own test runner, without Chrome: the prepared profile and its alarm, the
  harness's small checks, the page registries, and the page's own logic
  (stores, timers, filters, the fit badge, progress; OVERNIGHT-DECISIONS.md
  entry 5). The pre-push hook runs it. A `.test.ts` file never imports the
  browser fixtures; one in `web/src` imports only `node:` modules and the
  file beside it, and no file imports a test.

- `npm ci` installs the exact versions in `web/package-lock.json`;
  `web/.npmrc` runs no install scripts and prefers npm's cache, so it works
  offline after the first run. npm and the installed Google Chrome are tools
  only (the owner's decision, 2026-11-19): nothing from them goes into the
  Gateway, and no browser is ever downloaded.
- `npm run typecheck` is the TypeScript type check (`tsc --noEmit`, strict)
  of the page (`tsconfig.json`) and of the build script and the browser and
  Node tests, those beside the page's files included (`tsconfig.node.json`).
- `cargo xtask web-check`: no `.ts` file over 500 lines; no file outside a
  screen's or part's folder (`web/src/screens/<name>/`,
  `web/src/parts/<name>/`) imports it; imports go one way, `core` ←
  `services` (shared state, one store per subject) ← screens and parts, so
  `core` never imports `services`; `registerScreen` and `registerPart`
  are called only in that folder's `register.ts`, and no two screens share
  a hash; every package in `package-lock.json` has an allowed license (the
  list in `deny.toml`) and comes from the npm registry, and `package.json`
  pins exact versions; only `web/tests/harness/fixtures.ts` uses
  Playwright itself (other test files `import type` only), every
  `*.spec.ts` takes `test` from those guarded fixtures and none uses
  `test.fail`; no other file names a way to start or drive a browser,
  overrides the fixtures (`.extend`, `.use`) or calls `.pause`; test files
  import only `node:` modules, Playwright's types and files under
  `web/tests` or `web/src` (Node tests may also import `jsdom`, a
  test-only document for checking the cleaning of model cards;
  OVERNIGHT-DECISIONS.md entry 66); no Node test reaches the fixtures; every test file is a `web/tests/**/*.spec.ts`,
  a `web/tests/**/*.test.ts` or a `web/src/**/<name>.test.ts` beside its
  `<name>.ts`, which a runner runs; and a fresh build
  (`node build.ts`, into a temporary folder) equals the committed
  `web/dist`. After changing the page, run
  `npm run build` in `web` and commit `web/dist`.
- `npm test` runs the browser tests (`web/tests/**/*.spec.ts`) with Playwright
  in the installed Chrome. Each test starts the built Gateway through the
  conformance crate's `browser-gateway` program, in its own temporary
  folder with the test safeguard, and stops it and removes the folder
  afterwards; it fails on any request to a host other than the Gateway and
  the stand-in Workshop (`web/tests/harness/standin.ts`, which copies
  Workshop's panel as `web/WORKSHOP-PANEL.md` describes). A browser test's
  title starts with its spec ID like a Rust test's name (`s20_9_...`), and
  the ID check reads those titles too.

`cargo xtask tidy` prints the architecture-check report.

`cargo xtask harness-tests` runs the Harness client's own tests at the pinned
commit in a temporary checkout (C-17.1, layer 1; see `crates/xtask/README.md`).
It is not part of the list above (it compiles much of Runvil); run it on its
own, never beside another suite.

## Spec IDs and `not-yet-built.txt`

- The ID check reads the spec from `../gateway-spec` (a checkout beside this
  repository) and fails if it is missing.
- A test covering a spec ID starts its name with the ID in lower case, `-`
  and `.` written `_` (`c3_4_launch_with_workshop_lock_held`); one test may
  name several (`c3_3_c3_5_...`).
- `not-yet-built.txt` lists every ID that is not fully built. A plain line
  (`S-4.1`) is an ID with no test yet. A line
  `C-3.5  partly built: <what is still missing>` is an ID that has a test
  but is only partly built.
- When an ID's first test is written and the ID is fully built, remove its
  line. If it is only partly built, turn its line into a `partly built:`
  line that says exactly what is missing. The owner's rule (2026-11-18): a
  partly built line comes off only when the ID is fully built. The list
  only shrinks.
- The ID check fails when a plain line's ID has a test, when a partly built
  line's ID has none, when a partly built line does not say what is
  missing, and when an ID is listed twice.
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
above, then the page's checks.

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
