# Handoff: end of sprint 10 (2026-11-21, 10:30 PM)

Read CLAUDE.md first. The order of work is [ROADMAP-ORDER.md](ROADMAP-ORDER.md).
For the owner: [CHECKLIST-SPRINT-10.md](CHECKLIST-SPRINT-10.md) says what to try.

## Sprint 10 (evening of 2026-11-21): feature 9, parts 9a to 9d and half of 9f

Plan and notes: [PLAN-9.md](PLAN-9.md) (its "Done: 9a" to "Done: 9f (first half)" say
what the Gateway now does). Decisions 165 to 199 in OVERNIGHT-DECISIONS.md.
Each part was built test-first, reviewed by a fresh helper, fixed
test-first, and pushed with every check passing (browser tests included).

- 9a: the newest llama.cpp release instead of the pinned b12503, the build
  picked for the graphics card (nvidia-smi, Windows adapter names,
  hipinfo/rocminfo; the look lives in `system/` for feature 13 to reuse),
  CUDA builds with NVIDIA's libraries, step-down only (vulkan, then cpu).
- 9b: `runvil-gateway --install-llama-cpp [--backend ...] [--llama-tag ...]
  [--confirm-large]`, the remembered build, the 1 GB confirmation.
- 9c: the llama.cpp job and its progress, 503 `model_provisioning` while
  the automatic install runs, `GET /admin/llama/update`, the day-long kept
  release, GitHub's rate-limit hold.
- 9d: `POST /admin/llama/install`, `GET /admin/llama/backend`, looking for
  the program again after an install.
- 9f, first half: release notes turned into a list of changes, kept as
  plain data (S-13.29, S-13.30); the route itself (S-13.28) is not built,
  so nothing answers with it yet (decisions 197 to 199).

Sprints 8 and 9 (features 3, 38a, 4 to 8) are summed up in git history
(301abc0's HANDOFF.md) and OVERNIGHT-DECISIONS.md 71 to 164.

Feature 22 was not reached (no new feature after 9:15 PM).

## Next (sprint 11)

1. Feature 9's last parts, in PLAN-9.md's order: 9e (update and switch
   while running), 9f (release notes), 9g (processor fallback).
   For 9f, build the route next and settle decisions 198 and 199 with it.
2. The llama.cpp page (S-20.31) needs a sketch in the mock's style and the
   owner's OK first: the mock has no llama.cpp screen (decision 176).
3. Then feature 22 and the rest of batch 2 (ROADMAP-ORDER.md).
4. The four answered items below (decisions 161 to 164), when the owner
   says.

## Waiting for the owner from sprint 10

- Building llama.cpp from source (S-13.18): skipped, a hard stop. GitHub's
  source archives have no published checksum, and this laptop has no C++
  build tools (decision 165). For the owner and the spec side.
- LATER.md's "also check the pinned digest": there is no pinned build any
  more; drop it? (decision 173)
- Small choices made while the owner was away, all easy to change:
  decisions 166 to 199 (196: the install route's answer while start-up
  is still looking for llama.cpp, for the owner to confirm).

The four answers below were recorded but NOT built (they were not on the
owner's sprint 10 list).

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
- Sprint 10: a full conformance run often gets moved to the background by
  the tool after ~3 minutes; helpers stop it by pid and rerun it in smaller
  pieces, then remove any `%TEMP%\rgw-*` folder it left. Backticks inside a
  double-quoted `node -e` in Git Bash are eaten as commands: use the Edit
  tool or a heredoc file for Markdown with code marks.
- A PowerShell rename once garbled a source file; helper briefs now say
  "no PowerShell text replaces on source files".
