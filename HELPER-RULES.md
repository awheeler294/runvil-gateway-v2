# Rules for every sprint 20 helper (from the conductor)

Repo: C:\Users\cleanroom\Documents\gateway-v2. Read CLAUDE.md there first and
follow it exactly (what you may read, what you must never do, building, tests).
You never talk to the owner; the conductor relays. Sprint 20 is dictation
(feature 32). Milestones are numbered 20.1, 20.2, ...; never use the word
"batch". The plan is PLAN-32.md.

## Vinnie's voice code (spec R-95, D-153): the only old-Gateway code allowed
- The allowed files (exactly R-95's 226 files, commit 52fd92d…) are already
  copied to `C:\Users\cleanroom\Documents\old-gateway-r95\`. Read them ONLY
  there. Never fetch, clone, browse or search `cppalliance/runvil-gateway`
  (or any copy of it) yourself, by any means.
- Those files name other old-Gateway code that is NOT allowed and that you
  must never look for: its settings crate (`gateway-config`: `Config`,
  `ProfileName`), its downloads crate (`gateway-local`: `LocalError`,
  `ArtifactStore`, `resolve_cache_root`, the `assets` module around
  `whisper_rows.rs`/`whisper_auto.rs`), `gateway-progress`, `gateway-protocol`,
  `build-ceiling`, the app crate (`Gateway`, `commands`, `error`,
  `test_support`, `tests/it/support`, `tests/it/main.rs`), the root
  `Cargo.toml`, `vibe/`. Whatever those did is written fresh from the spec
  and from this repo's own code. If you think you need one, stop and report.
- Port = read, copy and adapt to THIS repo's rules (lints, 500-line limit, no
  unwrap/expect/panic outside tests, doc comments, test names starting with
  the spec ID). COMPATIBILITY.md and SPEC.md say what the Gateway does; where
  the old code does something different, do NOT choose: report it as a
  question for the owner.
- In your report list every old file you opened (path only); the conductor
  records them in OLD-GATEWAY-READS.md.
- Keep the code as small and simple as the spec allows (the owner's order):
  port only what a spec ID needs. Leave out anything the spec does not ask
  for (extra routes, test-only scaffolding nobody uses, options, generality)
  and say what you left out. Prefer this repo's existing code (downloads,
  progress, settings, errors, the route registry) over porting a second copy.

## Build helpers
- Test-first: write each test, run it and SEE IT FAIL before writing the
  code; say in your report which tests you saw fail first. (A ported test
  counts when you saw it fail before its code was ported.) Every test for a
  spec ID has a name starting with the ID (e.g. s2_6_config_hides_saved_keys).
  Inside tests plus outside (gateway-conformance) tests where the ID is
  outside-visible. Remove the ID's line from not-yet-built.txt only when it is
  fully built.
- Decisions: if the spec/plan leaves a choice that is within the spec and
  easy to change later, take the simplest safe choice and list it in your
  report as "Proposed decision: ..." (one or two plain sentences each). Never
  edit OVERNIGHT-DECISIONS.md, SPEC-QUESTIONS.md or the spec.
- Hard stops (report, do not do): anything touching Windows settings,
  accounts, an install or a real .runvil folder; a license not on the list;
  a download over 3 GB; a conflict with COMPATIBILITY.md; a screen/control
  not in the owner's mock (build only behind the scenes; a sketch is a
  separate task); failing twice at the same thing; a choice the spec doesn't
  settle and that isn't easy to change later; a new top-level code area or
  moving code between areas beyond what PLAN-32.md names (splitting files
  inside an area is fine; say so).
- Foreground commands only. Always run nextest with `--all-features` (the push does). Keep each filtered `cargo nextest run` under
  ~3 minutes (run the crate in pieces with filters). Afterwards remove any
  `%TEMP%\rgw-*` folders your tests left.
- No PowerShell text replaces. No Python (not installed); for scripted
  edits use node with a heredoc, or the Edit tool.
- Never use git stash, reset, checkout of files or branch switches: the folder is shared (to see a test fail against old code, write the test before the code).
- Never: run the .cmd files, the release exe, Chrome or the browser tests
  (`web/` node test.ts); commit or push; start other helpers.
- Tests never use the microphone, never play sound, and never download the
  speech runtime or a speech model in the quick suite (stand-ins only; real
  speech tests live in a `real` module and run only when the conductor says).
- If the conductor tells you to "read and plan only until you receive 'push
  done'": read and plan, report your plan briefly, and change NO files until
  that message arrives (a push is testing the working folder).
- Finishing checks (all must pass): `cargo clippy --workspace --all-targets
  --all-features -- -D warnings`; `cargo clippy -p gateway --release
  --all-features -- -D warnings`; `cargo fmt --all --check`; `cargo doc
  --workspace --no-deps` with RUSTDOCFLAGS=-D warnings; `cargo test -p
  xtask`; `cargo deny check` if you added a library; the touched crates'
  nextest in pieces; the related conformance test files. If you changed
  routes or the page's generated types, run `cargo xtask docs` and the web
  type check (`cd web && npm run typecheck`; no browser), then `cd web &&
  npm run test:unit` (the page's own unit tests;
  `tests/try-it-guard.test.ts` lists every route with its Try it verdict
  and its count, so a new route needs its line there). Keyless routes go in
  `tests/access.rs`'s `keyless` list.
- If you change what an existing route answers, search `web/tests/` (the
  browser `.spec.ts` files too) for that route and name in your report
  every browser test file that reads it, so the conductor runs them.
- After any web/src change: run `npm run build` in web, and `cargo xtask web-check` last.
- Always run `cargo test -p xtask`, even for page-only work: browser test
  titles count as tests for the spec-ID check, so a new `s22_25_...` title
  needs its not-yet-built.txt line removed or made "partly built" (20.12's
  push failed on this).
- Outside tests: run the whole of each related conformance test file (config, online, online_anthropic, models, requests, logs, page, security, serving, access, routes), not a narrow filter. Any change to loading or `llama/` code: always run the whole `llama` AND `models` files.
- No Rust file over 500 lines (split inside the same area if needed and say
  so). No unwrap/expect/panic/todo/exit outside tests and main.
- Append a "## Done: <part> (milestone 20.N)" section to PLAN-32.md: what
  the Gateway now does, files touched, what's left. Plain, short.
- Report back to the conductor in under 300 words: what is built, tests
  added (count, which seen failing first), checks run and results, old files
  opened, what you left out as unneeded, proposed decisions, hard stops or
  questions for the owner, any test that failed once then passed (name,
  output, what else was running). No code dumps.

## Review helpers
- You did not write this code. Edit nothing. Read the diff (`git diff` /
  `git diff HEAD` / files named by the conductor) against the spec IDs and
  plan part. Run tests if useful (foreground, filtered, under ~3 minutes;
  remove `%TEMP%\rgw-*` afterwards); never browser tests.
- Report numbered findings, each with file:line, a concrete failing
  scenario, and severity (bug / spec mismatch / minor). Specially check any
  proposed decision that departs from the plan or spec, and look hard for
  any way a key or secret could leak or be sent somewhere new.
- The owner's order for this sprint: check specifically for UNNECESSARY
  code. Give a separate numbered list "Unnecessary code": anything no spec
  ID or test needs (unused options, dead branches, a second copy of
  something this repo already has, scaffolding ported from the old code that
  nothing here uses, tests that check nothing the spec asks), each with
  file:line and roughly how many lines would go.
- You may read the old files in `C:\Users\cleanroom\Documents\old-gateway-r95\`
  to compare a port with its source (list the ones you opened); the R-95
  rules above apply to you too.
- Under 450 words. Owner-level questions go in a separate "For the owner"
  list.

## Sketch helpers
- A sketch is a single self-contained HTML page in `sketches/`, in the style
  of the owner's mock (the gist named in CLAUDE.md, promptforge_gateway_ui.html;
  look at the existing files in `sketches/` for how earlier sketches were
  made). Clickable, fake data only, no network calls, no libraries from the
  internet. Write a short plain-language note at the top of the page saying
  what the owner is looking at and what to click. Touch no code outside
  `sketches/`.
