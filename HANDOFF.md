# Handoff: sprint 16 (2026-11-25), in progress

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md). Build notes per milestone:
[SPRINT-16-BUILDS.md](SPRINT-16-BUILDS.md). Plan: [PLAN-34a.md](PLAN-34a.md).

## Sprint 16 so far: all pushed with every check passing

Weekly usage 94% at the start, 98% at this note; the owner said to keep
going past 95% (they reset at 98%).

- 16.1 (test clean-up): the connection resets of 2026-11-24 were the owner
  ending test Gateways in Task Manager, because SWAP-IN-NEW-GATEWAY.cmd
  counted every `runvil-gateway.exe` (the owner confirmed). Both swap files
  now check only whether Workshop's own `runvil-gateway.exe` file is in
  use. Nothing else clashes (KNOWN-PROBLEMS.md).
- 16.2, feature 29a: an existing connection keeps its own address
  (decision 449, SPEC-QUESTIONS.md row 40); decision 450 for an entry with
  no address.
- 16.3, feature 34a part a: the page's services and rules for the Remote
  page, behind the scenes (decisions 451 to 459, PLAN-34a.md).
- 16.4, feature 34a part b: the "changes not applied" bar (approved
  sketch). Its first push failed 10 browser tests, all test mistakes,
  fixed in 74648f6.
- 16.9, feature 29a part 29a-2 a: the Anthropic translation as plain
  functions (decisions 469 to 472).
- 16.10, feature 29a part 29a-2 b: chats reach Anthropic end to end
  (decisions 473 to 476; 476 fixed a key sent twice when a connection's
  own headers also held one). Try it in Notepad: PLAN-29a-2.md's Done note.

## Next

1. The owner's review of `sketches/remote-page.html` and PLAN-34a.md's
   questions 1 to 6, plus one wording question (a 412 on Revert; see
   below). With the OK: 16.5 to 16.8 as PLAN-34a.md says, ending with the
   release build and the owner's "How you try it" steps (fix step 5's
   "32K ctx": Workshop needs 32,768, the page shows 32,000 as 32K).
2. 29a-2 (PLAN-29a-2.md): 16.11 (E-1.9, E-1.10), 16.12 (E-1.14; waits on
   question 9 below), 16.13 (Anthropic on the page; after 16.5 to 16.8).
   Then 29a-3, 31, 38b, each with a plan helper first.

## How the conductor works (keep doing this)

Helper rules: copy
`C:\Users\CLEANR~1\AppData\Local\Temp\claude\6d0a90a459365fa2\157b0c47-3d7b-47f7-88dd-58921aa5208a\scratchpad\helper-rules.md`
into the new scratchpad. A fresh reviewer per milestone; fixes go back to
the builder; while a push runs, the next helper only reads. Push in the
background to a log and read its tail; then
`cargo build --release --locked -p gateway --bin runvil-gateway`.
Helpers never run browser tests; the conductor reruns failing browser
files with `node test.ts --owner-approved tests/<file>.spec.ts` in `web/`.
Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
release exe.

## Waiting for the owner

- The Remote page sketch and PLAN-34a.md questions 1 to 6 (recommended:
  yes; hidden; yes; yes; yes; yes).
- PLAN-29a-2.md questions: Anthropic added at its own address and format
  (recommended); E-1.14 refuses a `${NAME}` key reference (recommended);
  S-16.33 to S-16.35 wait for the spec side (recommended); a user's empty
  message left out of an Anthropic chat (recommended; spec says keep it).
- Revert after someone else changed the settings: recommended words "The
  settings changed since you opened this. Look over the changes and choose
  Revert again." (today it says "... Check your change and save again.").
- Still open from before: 12.10's tray fix try; the Stop button sketch.
