# Handoff: sprint 16 (2026-11-27), continue in a fresh session

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md), section "The order from 2026-11-26",
as changed by the owner's decision 535 (below). Build notes:
[SPRINT-16-BUILDS.md](SPRINT-16-BUILDS.md). Keep numbering this sprint's
milestones 16.x; the next free numbers are 16.48, 16.49, then 16.50 on
(16.32 is reserved for the swap installer's last part, moved later).

## Done in sprint 16 (all pushed, every check passing, release built)

16.1 to 16.31 and 16.33 to 16.47, except 16.32 (moved later) and 16.48,
16.49 (next). Highlights since the last handoff:
- 16.15, 16.17: two real timing bugs (a waiting launch; a clean stop while
  a model starts).
- 16.8: the end-to-end Remote test and the owner's try-it steps.
- 16.16: the spec update review (SPEC-UPDATE-2026-11-26.md); its fixes
  16.18 to 16.24.
- 16.11 to 16.13: Anthropic's rest (routes, secrets, Anthropic on the page).
- 16.14: Settings > Engines.
- 16.25 to 16.29, 16.38: web search (PLAN-31.md).
- 16.33 to 16.37: model names (PLAN-10.md).
- 16.39 to 16.43: the API reference (PLAN-38B.md), Settings > API and /docs.
- 16.44 to 16.47: Model folders under Local (PLAN-22-LAST.md).
- 16.30, 16.31: the swap installer's logic and message boxes
  (PLAN-SWAP-INSTALLER.md).

## The owner's decisions this sprint (OVERNIGHT-DECISIONS.md)

485, 486, 512 (the big set: web search, both sketches, the installer,
--alias, plain http refused), 531 (Slow after 5 s; Brave's result-fields
page may be read; extra_snippets; dated installer backups; Workshop required
in the folder), 532 (Expand all / Collapse all on the API page, both tabs;
Settings reference cards become collapsible), 533 (API becomes its own
left-menu item between Logs and Settings: Local, Remote, Profiles, Logs,
API, Settings; /docs keeps working), 534 (one unsafe function for the
installer's message box), 535 (priority: installer later). Plans also hold
proposed-and-accepted decisions: PLAN-31.md 487-496, PLAN-SWAP-INSTALLER.md
497-503, PLAN-10.md 504-511, PLAN-38B.md 513-522, PLAN-22-LAST.md 523-530.
New spec questions: SPEC-QUESTIONS.md rows 47 to 56.

## Next, in order (decision 535)

1. **16.48** (PLAN-22-LAST.md 16.48 section and its two "Added to 16.48"
   notes): the Model folders' "Slow" with the owner's 5 seconds per folder
   (S-19.41; keep 16.44's one-walk-per-folder guard); API moved out of
   Settings to its own menu item (decision 533; update caches.spec.ts,
   llama-cpp.spec.ts, api-docs.spec.ts, docs-page.spec.ts); "Expand all" and
   "Collapse all" beside the filter box on both API tabs (decision 532).
2. **Try it** on the API page (ROADMAP-ORDER.md item 7a): a sketch helper
   drew `sketches/api-try-it.html` (check it's there; if the sketch helper's
   report is missing, look at the file and its note). Send it to the owner
   with its questions, wait for the owner's OK, then plan (reading requests
   first, then changing ones with "Are you sure?") and build.
3. **16.49, web search leftovers** (decision 531): read Brave's one page
   describing each web result's fields, only for the age and site-name
   names (CLAUDE.md), read them, and add `extra_snippets=true` to the Brave
   call (SPEC-QUESTIONS.md row 55). PLAN-31.md's Done sections say where
   (`chat/web_search/answer.rs`, `ask.rs`).
4. Then the rest of the Opus work: ROADMAP-ORDER.md items 9 to 15 (12, 14,
   35, 27, 28, 39, 42), each with a plan helper first; then item 16 (16.32,
   the installer file to try).

## How the conductor works (keep doing this)

- Helper rules: copy
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\c1cf0170b4415f4d\a78c5dc6-e2d5-4f75-a7af-ef2a5641d3af\scratchpad\helper-rules.md`
  into the new scratchpad (it now also says: never git stash/reset/checkout).
- Push script: copy `push.sh` from the same scratchpad. The pre-push hook
  (.githooks/pre-push) runs every check in CLAUDE.md; the script adds the
  gateway release clippy, `git push origin main`, and the release build.
  Run it in the background to a log; read the log's `===`, Summary,
  `passed (` and `all checks` lines.
- One builder at a time; a fresh reviewer (sonnet) per milestone; fixes go
  back to the builder; key, security or installer fixes are re-checked by
  the same reviewer. While a push runs, the next builder only reads and
  waits for "push done" (builders usually hand back with a plan; send
  "push done" when the push ends, with any decisions).
- The conductor runs the browser tests the builder names:
  `node test.ts --owner-approved tests/<file>.spec.ts ...` in `web/` (one
  Chrome, alarm on). The pre-push hook runs them all again.
- Commit only named paths (`git add <paths>`); the pre-commit hook runs
  `cargo fmt --all --check` on the whole folder, so a builder's unformatted
  files block any commit until it formats.
- After each milestone: a two-line note in SPRINT-16-BUILDS.md; the push
  rebuilds the release.
- Before each milestone check the weekly usage
  (`mcp__ccd_session_mgmt__get_usage`); tell the owner and pause at 98%.
- Hand over at 70% of context (the owner allowed 80% for the night of
  2026-11-26 only).
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## Waiting for the owner

- The Try it sketch, `sketches/api-try-it.html` (sent to the owner at the
  handoff), and its seven questions, each with a recommendation in the
  page's note: (1) first version reading only (GET); (2) no Try it for
  POST /shutdown, a red "Are you sure?" for apply, unload, clearing caches
  and removing model files; (3) no Try it for routes whose body or header
  is a key; (4) answer headers: only content type, size and ETag; (5) no
  Try it for endless answers (GET /admin/progress), chats sent whole only;
  (6) POSTs that change no settings (chat, web search, token check) in the
  second version with a lighter warning that a provider may charge;
  (7) Try it on /docs too. Build nothing of Try it before the owner's OK.
