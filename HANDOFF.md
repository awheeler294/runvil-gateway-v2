# Handoff: start sprint 17 (2026-11-27)

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md), section "The order from 2026-11-26",
as changed by the owner's decisions 535 and 536 (items 7a to 7f, then 9 to
19). Number this sprint's milestones **17.1, 17.2, …** (the owner,
2026-11-27), each naming its feature. Start a new build-notes file,
SPRINT-17-BUILDS.md, in the style of [SPRINT-16-BUILDS.md](SPRINT-16-BUILDS.md).

## Sprint 16 in short (all pushed, every check passing, release built)

48 milestones, 16.1 to 16.48 except 16.32 (the installer's last part,
moved later by decision 535; it becomes a 17.x milestone when its turn
comes) and 16.49 (the web search leftovers, now ROADMAP item 7e).
- 16.15, 16.17: two real timing bugs (a waiting launch; a clean stop while
  a model starts).
- 16.8, 16.11 to 16.13: the Remote page end to end; Anthropic's rest.
- 16.14: Settings > Engines.
- 16.16 and 16.18 to 16.24: the spec update review and its fixes
  (SPEC-UPDATE-2026-11-26.md).
- 16.25 to 16.29, 16.38: web search (PLAN-31.md).
- 16.33 to 16.37: model names (PLAN-10.md).
- 16.39 to 16.43, 16.48: the API reference (PLAN-38B.md), now its own menu
  item at #/api, with /docs.
- 16.44 to 16.48: Model folders under Local (PLAN-22-LAST.md), "Slow" after
  5 s.
- 16.30, 16.31: the swap installer's logic and message boxes
  (PLAN-SWAP-INSTALLER.md).

## The owner's decisions (OVERNIGHT-DECISIONS.md)

Sprint 16: 485, 486, 512, 531 to 539. The newest: 535 (installer later),
536 (visible parts of the page first), 537 (Try it sketch approved with
seven recommendations), 538 (Logs and Profiles sketches approved), 539
(the API page's code moved to web/src/screens/api). Plans hold
proposed-and-accepted decisions: PLAN-31.md 487-496, PLAN-SWAP-INSTALLER.md
497-503, PLAN-10.md 504-511, PLAN-38B.md 513-522, PLAN-22-LAST.md 523-530.
Spec questions: SPEC-QUESTIONS.md rows 47 to 56 are new. LATER.md has the
new later items.

## Next, in order (sprint 17)

1. **Try it** on the API page (ROADMAP-ORDER.md item 7b): approved sketch
   sketches/api-try-it.html and decision 537 (reading requests first, the
   seven rules). A plan helper first (PLAN-TRY-IT.md), then build.
2. **28 Logs and the request monitor** (item 7c): approved sketch
   sketches/logs.html, decision 538. Plan, then build.
3. **Profiles as its own menu item** (item 7d, split out of 35): approved
   sketch sketches/profiles.html, decision 538 (its speech-model part waits
   for 32). Plan, then build.
4. **Web search leftovers** (item 7e, decision 531): read Brave's one page
   describing each web result's fields, only for the age and site-name
   names (CLAUDE.md); add `extra_snippets=true` (SPEC-QUESTIONS row 55).
   Where: `chat/web_search/answer.rs` (`unnamed_fields`), `ask.rs`.
5. **27 Security extras** (item 7f), then items 9 to 13 (12, 14, 35's
   Settings/Secrets/Security/Gateway screens, 39, 42), item 14 (the
   installer file to try), item 15 (old bugs, third check).

## How the conductor works (keep doing this)

- Helper rules and the push script are in the shared notes folder:
  `C:\Users\cleanroom\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_8bbc303f-167f-4c1d-9d5a-28af70de52e8\`
  (`helper-rules.md`, already set for sprint 17; `push.sh`). Copy both into
  the new scratchpad.
- The pre-push hook (.githooks/pre-push) runs every check in CLAUDE.md;
  push.sh adds the gateway release clippy, `git push origin main`, and the
  release build. Run it in the background to a log; read its `===`,
  Summary, `passed (` and `all checks` lines.
- One builder at a time; a fresh reviewer (sonnet) per milestone; fixes go
  back to the builder; key, security or installer fixes are re-checked by
  the same reviewer. While a push runs, the next builder only reads and
  waits for "push done" (builders usually hand back with a plan; send
  "push done" when the push ends, with any decisions). Sketch helpers
  (sketches/ only, no builds or tests) may run beside a builder when the
  owner asks for sketches early.
- The conductor runs the browser tests the builder names:
  `node test.ts --owner-approved tests/<file>.spec.ts ...` in `web/` (one
  Chrome, alarm on). The pre-push hook runs them all again.
- Commit only named paths; the pre-commit hook runs `cargo fmt --all
  --check` on the whole folder, so a builder's unformatted files block any
  commit until it formats.
- After each milestone: a two-line note in the sprint's builds file; the
  push rebuilds the release.
- Before each milestone check the weekly usage
  (`mcp__ccd_session_mgmt__get_usage`); tell the owner and pause at 98%.
- Hand over at 70% of context unless the owner says otherwise.
- The owner prefers very short replies while work runs; full summaries at
  hand-overs.
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## Waiting for the owner

- Nothing waiting.
