# Handoff: sprint 14, mid-day (2026-11-23, 8:20 AM)

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md). Build notes per milestone:
[SPRINT-14-BUILDS.md](SPRINT-14-BUILDS.md). This session passed half its
context, so it hands over; the owner asked for a fresh session to carry on.

## The owner's orders for sprint 14 (still in force)

- Runs until 7 PM; don't start a new milestone after 5:30 PM.
- Conductor; helpers one at a time; helpers never start their own.
  Milestones 14.1, 14.2, … (14.5 is next), each naming its feature.
- Every milestone: the usual routine (test-first build, a fresh reviewer,
  fixes, commit, push), plus a fresh release build with a two-line note in
  SPRINT-14-BUILDS.md.
- Order: carry on through the online models group in ROADMAP-ORDER.md's
  order: 37a-f, 37a-g, 25, 38b, 29a-1 (OpenAI-style), 34a (the Remote page,
  with the approved "changes not applied" bar), 29a-2 (Anthropic), 29a-3
  (Gemini), 31. Each 29a part and 34a ends with a build the owner can try.
- Page parts not in the owner's mock: write the sketch, build behind the
  scenes, keep going; tell the owner when a sketch is ready (the owner
  reviews today). The full list is `sketches/MISSING-FROM-MOCK.md`; the
  owner said "don't sketch anything yet" except the bar (approved).
- If this session passes 50% of its context: write HANDOFF.md, commit,
  push, and start a fresh session from it (the owner approves).
- By 7 PM: the final release build, a short summary with milestone
  numbers, a short checklist for the owner (no command line or typed web
  addresses), and the "Waiting for you" list.

## Sprint 14 so far: all pushed with every check passing

- 14.1, feature 26: keys in endpoint headers and a model's `env` show as
  `"***"`; `"***"` sent back keeps the value (decisions 397, 402).
- 14.2, feature 26: `${NAME}` references may be added to any setting only
  by hand edit; messages never show a variable's value (398, 406, 407, 411).
- 14.3, feature 37a part d: the change log, export and import (412, 413).
- 14.4, feature 37a part e: settings sections and the log level (414,
  415), plus the chat-template timing fix (416; KNOWN-PROBLEMS.md).
- Also: the owner's answers (397 to 401, 404 to 410), spec questions 24 to
  32, 29a split by provider and 34a moved after 29a-1 (400, 401), the bar
  sketch approved (405), three later-list items.

## Next: 14.5, feature 37a part f (local model entries, E-1.8)

A helper read and planned it; its plan is accepted as decision 417 (start a
fresh build helper with PLAN-37a.md's 37a-f, decisions 390 to 417, and that
plan): new `settings/resources/local_models.rs` and
`local_models/routes.rs` reusing 37a-e's engine (`settings/resources.rs`,
`stage/routes/write.rs`); a small lookup in `library/target.rs`; 409/404
from inside the edit lock; DELETE answers `removed` with profiles changed
and aliases removed. Then 37a-g (aliases and profiles), then 25.

## How the conductor works (keep doing this)

- Helper rules: copy
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\c46694063da6ac9d\4a31c5ca-839e-44fb-8563-70cea20e08d5\scratchpad\helper-rules.md`
  into your own scratchpad and give its path in each brief (build, review
  and sketch helpers). Briefs: the plan part, spec IDs, decisions to read,
  what must hold (revision, dry runs, refusal lists, "***", `${NAME}` only
  by hand edit, change log), special checks.
- A fresh reviewer per milestone; security-heavy fixes go back to the same
  reviewer for a re-check (14.2 needed two). Fixes go back to the builder.
- While a push runs, the next build helper is told "read and plan only
  until you receive 'push done'"; accept or answer its plan, record its
  proposed decisions, then send "push done".
- `git push > <scratch>/push-<milestone>.log 2>&1` in the background (7 to
  12 minutes). Then `cargo build --release --locked -p gateway --bin
  runvil-gateway` and the two-line note.
- A test that fails once: record it in KNOWN-PROBLEMS.md and fix the cause
  (as 14.4's push did), never just rerun.
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
  release exe. Python is not installed; use node with a heredoc.

## Notes for whoever builds next

- `settings.rs` is near 500 lines (its `checked_document` moved to
  `settings/checked.rs` in 14.2); split inside the area before adding.
- 37a-e's engine (`settings/resources.rs`) is the shared path for every
  resource route: reuse it so all checks and the change log apply.
- minijinja stays pinned at =3.1.0 with `unstable_machinery`; template
  limits now 500 operators and 200 arithmetic operators per tag.

## Waiting for the owner

- Nothing waiting at handoff time. Still open from before: 12.10's hand
  try of the tray fix (steps in SPRINT-12-BUILDS.md); the Stop button
  sketch (the owner reviews it when feature 35 starts); spec-side rows in
  SPEC-QUESTIONS.md.
