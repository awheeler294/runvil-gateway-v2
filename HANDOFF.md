# Handoff: end of sprint 15 (2026-11-24)

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md). Build notes per milestone:
[SPRINT-15-BUILDS.md](SPRINT-15-BUILDS.md). Plan: [PLAN-29a-1.md](PLAN-29a-1.md).

## Sprint 15: 29a-1 done, all pushed with every check passing

A short run (the weekly usage was nearly gone: 89% at the start, 93% at
the end). 38b moved after the online models group (the owner, 2026-11-24).

- 15.1, feature 29a part 29a-1: the plan (decisions 430 to 437).
- 15.2: chats to OpenAI-style providers set up in gateway.toml; online
  models in /v1/models; S-16.9's checks; `model_not_local`. Fixes after
  review (decision 439): S-16.24's address checks on staged endpoints and
  on provider redirects; the flaky relay tag test (KNOWN-PROBLEMS.md).
- 15.3: the cloud sheet (download, copy, /admin/cloud-models, refresh;
  decisions 440, 441). Fixes (442): sheet redirects stay https and pass
  the address checks.
- 15.4: /admin/endpoints (list, connect, disconnect), applied with no
  restart (443 to 447; 443 and 444 provisional). Fixes (448).
- Online code lives in the existing chat, settings and download areas
  (decision 435); a separate `online` area is an owner question on LATER.md.

## Next (sprint 16)

First, find the cause of the connection resets in KNOWN-PROBLEMS.md
(2026-11-24: 3 tests failed once in a full run, error 10054). Then
decision 449: in `POST /admin/endpoints/{id}`, an existing
connection keeps its own address when no `base_url` is sent (test-first;
SPEC-QUESTIONS.md row 40). Then 34a (the Remote page, with the approved bar), then 29a-2 (it now also
holds S-16.33 to S-16.35 and E-1.9, E-1.10, E-1.14; decision 436), 29a-3,
31, then 38b. Each needs a plan helper first.

## How the conductor works (keep doing this)

Same as sprint 14's handoff: helper rules are copied into the scratchpad
(last copy:
`C:\Users\CLEANR~1\AppData\Local\Temp\claude\8be2b686ffbd089c\6918406d-4d9b-4985-85f3-5a51a6515bf6\scratchpad\helper-rules.md`);
a fresh reviewer per milestone, security fixes re-checked by the same
reviewer; while a push runs, the next builder only reads and plans until
"push done"; push in the background to a log and read its tail; then
`cargo build --release --locked -p gateway --bin runvil-gateway`.
Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
release exe.

## Known gap

Names that resolve to metadata or home-network addresses still pass the
redirect and staged-address checks until S-16.42's look-up-and-pin is
built (KNOWN-PROBLEMS.md).

## Waiting for the owner

- Try 29a-1 (steps in PLAN-29a-1.md, "How you try it").
- Answered 2026-11-24 (decision 449): rows 38 and 39 kept as built; row 40
  changes (above); the code layout stays as it is.
- Still open from before: 12.10's tray fix try; the Stop button sketch.
