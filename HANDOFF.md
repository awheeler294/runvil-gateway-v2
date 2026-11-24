# Handoff: end of sprint 14 (2026-11-23, evening)

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md). Build notes per milestone:
[SPRINT-14-BUILDS.md](SPRINT-14-BUILDS.md).

## Sprint 14: all pushed with every check passing

- 14.1, 14.2, feature 26: keys in headers and `env` hidden as `"***"`;
  `${NAME}` references only by hand edit.
- 14.3, 14.4, feature 37a parts d and e: change log, export and import,
  settings sections, the log level.
- 14.5, feature 37a part f: local model entries (decisions 417, 418).
- 14.6, feature 37a part g: aliases and profiles (419, 420). Feature 37a's
  core is done; access by a key's scope waits for feature 27.
- 14.7 to 14.11, feature 25 (PLAN-25.md, decisions 421 to 429): the
  Hugging Face token route, used from the next request; the token check;
  the relay (nothing uses it until feature 14's full `/health`, D-107);
  reading again without a refused token; the load route's own token
  header. Feature 25 is built apart from what waits for features 10, 11,
  14 and 23 (see not-yet-built.txt).
- Also: limited tools (nvidia-smi and others) now run in a job of their
  own and are stopped with what they started (decision 425,
  KNOWN-PROBLEMS.md); every Hugging Face client never asks for compressed
  answers, whatever features are on.

## Next

38b (docs made from the code, second part), then 29a-1 (OpenAI-style
providers, ending with a build the owner can try), 34a (the Remote page,
with the approved bar), 29a-2, 29a-3, 31. Each needs a plan helper first
(as 25 had: plan to the conductor, accepted plan recorded as a decision).

## How the conductor works (keep doing this)

- Helper rules: the previous conductor's copy is at
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\c1cf0170b4415f4d\e7bd1a2e-0e00-4df8-9e64-fc633c1e1c94\scratchpad\helper-rules.md`;
  copy it into your own scratchpad and give its path in each brief. It
  now says: always run nextest with `--all-features`, as the push does
  (14.9's first push failed on a test the helpers had run without it).
- A fresh builder per part when the last builder's context is large; a
  fresh reviewer per milestone; security-heavy fixes go back to the same
  reviewer for a re-check. Fixes go back to the builder.
- While a push runs, the next build helper is told "read and plan only
  until you receive 'push done'"; accept or answer its plan, record it as
  a decision, then send "push done".
- `git push > <scratch>/push-<milestone>.log 2>&1` in the background (7 to
  12 minutes; check the log's tail, since the exit code shown may not be
  the push's). Then `cargo build --release --locked -p gateway --bin
  runvil-gateway` and the two-line note.
- A test that fails once: record it in KNOWN-PROBLEMS.md and fix the cause,
  never just rerun.
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
  release exe. Python is not installed; use node with a heredoc.

## Notes for whoever builds next

- `settings/resources/named.rs` is the shared engine for named lists
  (aliases, profiles); moving local model entries onto it is on LATER.md.
- The security test `a_client_that_stops_half_way_through_its_headers_is_cut_off`
  always takes about 2 minutes (it waits for the 2-minute cut-off).

## Waiting for the owner

- Nothing new needs an answer. Spec-side rows 33 to 37 were added to
  SPEC-QUESTIONS.md (kept as built for now). Still open from before: 12.10's
  hand try of the tray fix (steps in SPRINT-12-BUILDS.md); the Stop button
  sketch (reviewed when feature 35 starts).
