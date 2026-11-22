# Handoff: end of sprint 8, part of sprint 9 (2026-11-21, 7 PM)

Read CLAUDE.md first (it changed today: the words "feature" and "sprint",
the mock/sketch rule, the "required now" items, R-4's repos, R-93's issue
tests, splitting files, ROADMAP-ORDER decides the order). The order of work
is [ROADMAP-ORDER.md](ROADMAP-ORDER.md).

## Where things stand

Everything below is pushed to cprevatte/gateway-v2 `main`; all pre-push
checks pass, including the browser tests (they run in pre-push again, one
Chrome per run, alarm on; the alarm never went off today).

**Sprint 8 (day of 2026-11-21):**
- Feature 3: the owner's answers recorded; C-2.3 and C-3.7 tests.
- Feature 38, early part (38a): GET /openapi.json, docs/openapi.json, the
  page's generated types (`cargo xtask docs`). PLAN-38A.md.
- Feature 4: the contract's file places under `<home>\.runvil`; every
  settings section read and checked; `${VAR}`; `.env`; old files.
- Feature 5: profiles and switching (C-7.x, C-12.2).
- Feature 6: command line, `diagnostics`, clean stop, the tray (the owner's
  sketch), Launch at Login, the installer's speech choice. The Settings
  page's stop button is NOT built: it belongs to feature 35 (sketch kept in
  sketches/stop-button.html).
- A bug fix: the browser opened File Explorer (tray work); now rundll32
  url.dll,FileProtocolHandler (decision 128, KNOWN-PROBLEMS.md).
- The spec was pulled (4a7197d, D-100 to D-125); the ID check's snapshot is
  at the top of not-yet-built.txt; SPEC-UPDATE-2026-11-21.md compares it
  with the code.

**Sprint 9 (started 2026-11-21 afternoon), PLAN-MVP2.md section 10:**
- 10.1 Cross-site blocking for every request (S-3.18).
- 10.2 The spec update's other changes (start order, parallel tool calls,
  stream 401/403, card anchors, the 32,768 note, R-93 addresses, new IDs).
- 10.3 `.env` through dotenvy; clap derive; float_roundtrip;
  system-proxy (Hugging Face and GitHub only; model servers never proxied).
- 10.4 Feature 7: who may connect.
- 10.5 Feature 8: model servers: records (rungateway.children.json),
  leftovers ended at start only when provably ours, a dead model server
  restarted once (review fixes: an abandoned restart always ends; only the
  starting request may abandon it). Not yet: showing the restart count,
  loads started by requests, Linux and macOS.

Decisions today: OVERNIGHT-DECISIONS.md 71 to 160.

## Next

1. Sprint 9's list is done (the section 1 changes, dotenvy, R-7's
   libraries, features 7 and 8). Answer-dependent leftovers are below.
2. Then batch 2 of ROADMAP-ORDER.md: 22, 10, 11, 12, 13, 23 (each needs the
   decisions listed there first).

## Sprint 10: the owner's order (2026-11-21, 5:39 PM), for a fresh conductor

The previous conductor passed 50% of its context and stopped before
starting sprint 10. The owner's order, in short (follow CLAUDE.md and
ROADMAP-ORDER.md; conductor plus one helper at a time; helpers never start
their own):

1. **Feature 9:** the newest llama.cpp build, picked for the computer's
   graphics card, with updates and the processor fallback (ROADMAP-MENU.md
   feature 9: S-13.1 to S-13.42, S-1.4, S-1.6, S-1.16; LATER.md's install
   items). Large (4 to 5 sessions): do it in parts, each pushed. Downloads
   only from ggml-org/llama.cpp official releases, checked against the
   published checksum; test downloads at most 3 GB, only with 5 GB free,
   into a temporary folder that is deleted and checked gone. NVIDIA and AMD
   paths can only be unit-tested here (QA.md).
2. **If there's time: feature 22** (models already on the computer: the
   Hugging Face cache, LM Studio, Ollama, folders). No page sketch is
   needed only if it adds nothing new to the page; otherwise write the
   sketch in sketches/ (in the mock's style) and leave the page part for
   the owner's OK. Never write to the real Hugging Face cache or other
   apps' folders; tests use temporary copies only.
3. **Every feature:** the usual routine (tests, behavior note, fresh-helper
   review, test-first fixes, commit and push), then a fresh release build
   and a two-line note for the owner.
4. **Timing:** no new feature after 9:15 PM. By 10:30 PM: the final build,
   a short checklist for the owner to try, and HANDOFF.md.
5. **Decisions while the owner is away:** within the spec and easy to change
   later: take the recommendation, write it in OVERNIGHT-DECISIONS.md, keep
   going. **Hard stops** (skip that item, write it down, continue with
   whatever else you can): anything touching Windows settings, accounts,
   any install or the .runvil folder; the alarm going off; a license not on
   the allowed list; a download over 3 GB; a conflict with COMPATIBILITY.md;
   failing twice at the same thing.
6. When the conductor passes 50% of its context: HANDOFF.md, commit, push,
   stop.

The four answers below were recorded but NOT built; they are not on the
owner's sprint 10 list, so leave them for the sprint after unless the owner
says otherwise.

## Answered by the owner (2026-11-21 evening): build first next sprint

- Card `#section` links jump inside the description (decision 161).
- An unreadable model size loads with 32,768 (decision 162).
- This computer's addresses never go through a proxy (decision 163).
- The Local page's "under 32,768 tokens" note waits for feature 36 (164).

## Waiting for the owner (older list; the four items above are answered)

- Card `#section` links (S-3.14, D-113): live links now, but they jump to
  the Local screen on Discover (headings lose their ids in cleaning). Plain
  text for now, or make them jump inside the card? (PLAN-MVP2.md 10.2)
- A model whose file header can't be read: the model server's own context
  size (built) or S-11.4's literal 32,768? (PLAN-MVP2.md 10.2)
- The Local page's "under 32,768 tokens" note (S-20.10) needs a sketch.
- Never send loopback addresses (a local Hugging Face mirror) through a
  proxy? (LATER.md; decision 143)
- SPEC-QUESTIONS.md: rows 1, 2, 5, 9 to 15 are open for the spec side.

## How the conductor worked today (keep doing this)

- One helper at a time. Every helper brief says: foreground only, never
  background (helpers still slip; if one reports "waiting on background
  work", tell it to stop that job by handle and rerun in the foreground),
  nextest per crate in runs under ~3 minutes.
- Each feature: build helper -> fresh review helper -> fixes -> commit ->
  `git push` (the hook runs everything, ~6 minutes, browser tests included)
  -> `cargo build --release --locked -p gateway --bin runvil-gateway` -> a
  two- or three-line "what's new and how to try it" for the owner.
- The pre-push hook tests the WORKING FOLDER, so no helper may edit files
  while a push runs: start the next helper with "read and plan only until
  you receive 'push done'", then send "push done" after the push.
- Pulling ../gateway-spec changes the ID check: record the new commit at
  the top of not-yet-built.txt and list new IDs (only with the owner's OK).
- Python is not installed; use node for scripted edits. In Git Bash, `nul`
  in a node -e string becomes /dev/null: use the Edit tool for .cmd files.
- The owner tries builds with SWAP-IN-NEW-GATEWAY.cmd (and goes back with
  SWITCH-BACK-GATEWAY.cmd). Never run them, and never run the release exe.
