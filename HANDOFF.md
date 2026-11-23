# Handoff: end of sprint 12 (2026-11-22, evening)

Read CLAUDE.md first (it now also holds: the Gateway and Workshop run
independently; GitHub access here is limited on purpose; milestone numbers;
the "Waiting for you" list). The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md): groups 1 to 8 with plain names.
Build notes per milestone: [SPRINT-12-BUILDS.md](SPRINT-12-BUILDS.md).

## Sprint 12 (day of 2026-11-22): milestones, all pushed with every check passing

Before 12.1 (no code): the owner re-ordered the roadmap (plain group names;
"what old settings need"; "old bugs, second check" moved before online
models; "Windows swap installer" added), and approved both sketches.

- 12.1, feature 22 part f: Remove from disk, the rest; files put in by hand removable (S-19.43).
- 12.2, features 9 and 22, the page: Settings screen frame, the llama.cpp section, "Show in Explorer".
- 12.3, feature 22 part h: folder browser and suggested folders; drives checked before any touch.
- 12.4, feature 22 part i: cache sizes (read only).
- 12.5, feature 22 part j: Clear (two review rounds; refuses whenever another app's folder could be caught up).
- 12.6, feature 22, the page: System section with cache sizes and Clear.
- 12.7, feature 10's part for old settings: the model list fields.
- 12.8, feature 12's part for old settings: load settings; a clean-stop race fixed.
- 12.9, feature 12's part for old settings: the chat template file.
- 12.10, feature 6: the tray icon stays while the Gateway runs (the owner's bug); waiting for the owner's hand try.
- 12.11, feature 23's part for old settings: a model given as a web link with a checksum.
- 12.12, features 9 and 22: the owner's small changes (decision 346).
- 12.13 and 12.14, old bugs, second check: 123 issues read; of 21 Gateway bugs 13 pass, 0 fail, 8 wait (ISSUES-SURVEY.md).
- 12.15, feature 26: plan (PLAN-26.md, six parts 26a to 26f).
- 12.16, feature 26 part a: safe writes, encrypted saved keys, the Gateway's own key.
- 12.17, feature 26 part b, first half: `GET /admin/env` (names only, never values) and the secret hint; `GET /admin/config` is left for sprint 13.

Decisions 280 to 362 in OVERNIGHT-DECISIONS.md; SPEC-QUESTIONS.md rows 17 to 23
added; KNOWN-PROBLEMS.md has the sprint's entries (one test that failed once
in a push with its name lost, now prevented; the clean-stop race, fixed).

## Next (sprint 13)

1. First, a small fix: the start-up read of the settings file has no drive
   check yet (decision 365); give it the 22h drive rules and the 1 MiB cap,
   test-first.
2. Feature 26's remaining parts in PLAN-26.md's order (26c includes the
   start-up half of S-11.16, decision 359; 26e includes E-1.22). Each part
   is a milestone: 13.1, 13.2, …
3. The owner's three answers from sprint 10 (decisions 161 to 163; 164 waits
   for feature 36).
4. Then the rest of "online models" in ROADMAP-ORDER.md's order: 37a, 25,
   38b, 29a, 34a with the "changes not applied" bar (sketch first, owner's
   OK), the model-folders screen right after that bar (sketch approved), 31.
5. Then "Windows swap installer": propose the details in plain language and
   wait for the owner's OK before building.

## How the conductor works (keep doing this)

- Helper briefs (see this sprint's pattern): read CLAUDE.md first; the
  plan part and spec IDs; test-first with ID names; inside plus outside
  tests; proposed decisions in the report, never edits to
  OVERNIGHT-DECISIONS.md; hard stops reported, not done; foreground only;
  filtered nextest under ~3 minutes; remove `%TEMP%\rgw-*`; no PowerShell
  text replaces; no Python; never the .cmd files, the release exe, Chrome
  or browser tests; no commit or push; finishing checks are clippy -D
  warnings (also `cargo clippy -p gateway --release --all-features -- -D
  warnings`, which caught unfulfilled `expect(dead_code)` in 22a), fmt,
  doc -D warnings, `cargo test -p xtask`, the crate's nextest in pieces,
  the related conformance files; append "Done: <part>" to the plan.
- Review briefs: a fresh helper, edits nothing, numbered findings with
  file:line, scenario and severity; special checks for any decision that
  departs from the plan or spec. Clear bugs and spec mismatches go back
  to the build helper to fix test-first; owner-level questions become
  decisions marked "For the owner".
- The pre-push hook tests the WORKING FOLDER: start the next helper with
  "read and plan only until you receive 'push done'", then push, then send
  "push done".
- `git push` runs everything (~6 minutes, browser tests included, one
  Chrome, alarm on). Then `cargo build --release --locked -p gateway --bin
  runvil-gateway`.
- `cargo deny` can fail on a newly published advisory: update only that
  library to the fixed version if its license stays on the allowed list,
  and record a decision.
- A test that fails once then passes goes in KNOWN-PROBLEMS.md (test, what
  it printed, what else was running).
- Keep each push's whole output in a log file in the scratch folder
  (`git push > <scratch>/push-<milestone>.log 2>&1`), so a failing test's
  name and text are never lost (sprint 12's lesson, KNOWN-PROBLEMS.md).
- Helpers sometimes miss the "push done" message and stop after reading:
  resend it with SendMessage; the helper resumes with its context.
- Owner-facing words: milestones numbered per sprint (13.1, 13.2…), each
  naming its feature; never "batch"; every status ends with "Waiting for
  you" (CLAUDE.md).
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
  release exe. Python is not installed; use node with a heredoc for
  scripted edits.

## Waiting for the owner

- 12.10's hand try of the tray fix (steps in SPRINT-12-BUILDS.md).
- SPEC-QUESTIONS.md rows 1, 2, 5, 9 to 23 are open for the spec side.
