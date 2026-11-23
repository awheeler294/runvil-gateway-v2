# Handoff: end of sprint 13 (night of 2026-11-22 to 23)

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md). Build notes per milestone:
[SPRINT-13-BUILDS.md](SPRINT-13-BUILDS.md).

## Sprint 13: milestones, all pushed with every check passing

- 13.1, feature 26: the start-up read of the settings file gets the drive
  rules (no network, device, no-device drive or other app's private
  folder) and the 1 MiB cap (decisions 366, 367).
- 13.2, feature 26 part b, second half: `GET /admin/config`, keys as `"***"`
  (368 to 371).
- 13.3, feature 26 part c: checks on extra options, `env` and chat
  templates; the template check reads minijinja's own tokens with limits
  against hostile templates (372 to 375).
- 13.4, feature 26 part d: staging, review and revert (376 to 379).
- 13.5, feature 26 part e: applying, writing the files, crash recovery
  (380 to 383).
- 13.6, feature 26 part f: settings take effect after an apply (384 to
  387). Feature 26 is finished behind the scenes; its page part is 34a's
  "changes not applied" bar (sketch first).
- 13.7, feature 3: the owner's sprint 10 answers 161 to 163 (388, 389).
- 13.8, feature 37a part a: revisions and revision checks (390 to 392).
- 13.9, feature 37a part b: refusals list each problem, E-1.5 (393 to 395).
- 13.10, feature 37a part c: dry runs, the change set, E-1.3's 409 (396).

Decisions 366 to 396 in OVERNIGHT-DECISIONS.md. KNOWN-PROBLEMS.md has one
new entry: a template timing test failed once under a busy push run; the
timing tests now run alone (fixed, not just rerun).

## Next (sprint 14)

1. Feature 37a's remaining parts in PLAN-37a.md's order: 37a-d (change
   log, export and import), 37a-e (shared rules, settings sections, log
   level), 37a-f (local model entries), 37a-g (aliases and profiles). Each
   is a milestone.
2. Then the rest of "online models" in ROADMAP-ORDER.md's order: 25, 38b,
   29a, 34a with the "changes not applied" bar (sketch first, owner's OK),
   the model-folders screen right after that bar (sketch approved), 31.
3. Then "Windows swap installer": propose the details in plain language
   and wait for the owner's OK before building.

## Notes for whoever builds next

- `settings.rs` is at 499 lines: split inside its area before adding.
- `web/src/types/` is generated in several files now (`api.ts`,
  `api-2.ts`, `operations.ts`); the generator splits on its own.
- minijinja is pinned at =3.1.0 with `unstable_machinery` (exempt from
  semver): any upgrade needs the template tests and a fresh review.
- Staged files beside `gateway.toml`: `gateway.toml.next`,
  `gateway.toml.next.base` (the record: per staged edit the staged-file,
  settings-file and staged-keys digests, plus who staged what),
  `gateway.secrets.toml.next`, and `gateway.secrets.toml.previous` during an
  apply. Every stop point is tested; keep it that way.

## How the conductor works (keep doing this)

- One rules file for all helpers (build and review), given by path in
  each brief; helpers report in under ~250 words. Briefs: the plan part
  and spec IDs, decisions to read, special checks. A fresh reviewer per
  milestone; security-heavy fixes go back to the same reviewer for a
  re-check (13.3, 13.4, 13.5, 13.6 each needed one or two).
- Helpers sometimes write tests with the code instead of first: ask them
  to "see each test fail first".
- The pre-push hook tests the WORKING FOLDER: start the next helper with
  "read and plan only until you receive 'push done'", push, make the
  release build, then send "push done" with answers to its proposals.
- `git push > <scratch>/push-<milestone>.log 2>&1` (6 to 12 minutes; run
  it in the background if it may pass 10). Then `cargo build --release
  --locked -p gateway --bin runvil-gateway` and a two-line note in the
  sprint's builds file.
- Owner-facing words: milestones numbered per sprint, each naming its
  feature; never "batch"; every status ends with "Waiting for you".
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
  release exe. Python is not installed; use node with a heredoc.

## Waiting for the owner

- 12.10's hand try of the tray fix (steps in SPRINT-12-BUILDS.md).
- Spec-side questions raised tonight, each with a recommendation in
  OVERNIGHT-DECISIONS.md: 369, 371, 373, 378, 381 and 382 (S-2.9), 387.
- SPEC-QUESTIONS.md rows 1, 2, 5, 9 to 23 are open for the spec side.
