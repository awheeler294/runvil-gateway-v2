# Handoff: sprint 16 (2026-11-25 and 26), continue in a fresh session

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md), section "The order from 2026-11-26:
Opus work first, then Fable work" (decision 484). Build notes:
[SPRINT-16-BUILDS.md](SPRINT-16-BUILDS.md). Plans: [PLAN-34a.md](PLAN-34a.md),
[PLAN-29a-2.md](PLAN-29a-2.md). Keep numbering this sprint's milestones
16.x (16.8, 16.11 to 16.14 are still free).

## Done in sprint 16 (all pushed, every check passing, release built)

- 16.1: the swap files wait only for Workshop's own Gateway (the cause of
  the 2026-11-24 connection resets; KNOWN-PROBLEMS.md).
- 16.2, feature 29a: an existing connection keeps its own address (449, 450).
- 16.3 to 16.7, feature 34a: the page's data and rules; the "changes not
  applied" bar; Add a model, Remote (providers with real logos where
  allowed); the Remote page with connections; Connect, Add selected and
  Remove (the key box is a masked text box, never a password field: 483).
- 16.9, 16.10, feature 29a part 29a-2: Anthropic translation and chats end
  to end (469 to 476).

## The owner's decisions this sprint (OVERNIGHT-DECISIONS.md)

477 (answers to the plans' questions; real logos), 478 (which providers
get logos; LEGAL-LIST.md), 479 (the page's menu and structure: Local,
Remote, Profiles, Logs, Settings; endpoints on Remote; Engines), 480 (Remote
sketch v2 approved; custom addresses wait for feature 30), 481 (logo code
in web/src/core), 482 (Gemini later), 484 (Opus work first, then Fable).
SPEC-QUESTIONS.md rows 41 to 46 are new, for the spec side. R-94 is in the
spec: logos are listed in LEGAL-LIST.md for the spec side to copy.

## Next, in order

0. **First, the waiting-launch race** (KNOWN-PROBLEMS.md, 2026-11-26):
   test-first fix in `crates/gateway/src/main.rs` `second_launch` and
   `startup/second.rs` (decide "live at once" before the waiting message),
   its own milestone (16.15, test clean-up), reviewed and pushed.
1. **16.8, feature 34a part f:** with endpoints on Remote (decision 479,
   already built in 16.6 and 16.7), what is left is one end-to-end browser
   test with the real Gateway and the fake provider (connect, Apply, the
   model in /v1/models answers a chat), the release build, and the owner's
   "How you try it" steps in PLAN-34a.md rewritten for the page as built
   (no command line, no Notepad; Remote in the menu; no Settings >
   Endpoints; step 5's "32K ctx": Workshop needs 32,768 while the page
   shows 32,000 as "32K", so say "a model of 33K or more"). Send the owner
   the steps.
2. **16.14:** rename the llama.cpp Settings section to Engines with
   llama.cpp inside (`web/src/parts/llama-cpp/register.ts` label and key,
   `#/settings/engines`; tests caches.spec.ts, llama-cpp.spec.ts,
   registry.test.ts). SPEC-QUESTIONS.md row 46 covers the address change.
3. **Anthropic's rest (PLAN-29a-2.md):** 16.11 (E-1.9, E-1.10), 16.12
   (E-1.14, refusing `${NAME}`: decision 477), 16.13 (Anthropic on the
   page: `HIDE_ANTHROPIC` off; added at its own address in its own format;
   a user's empty message left out of an Anthropic chat, decision 477).
4. **31 Web search** (plan helper first; the Brave `count` cap is an owner
   question).

## How the conductor works (keep doing this)

Copy the helper rules from
`C:\Users\CLEANR~1\AppData\Local\Temp\claude\6d0a90a459365fa2\157b0c47-3d7b-47f7-88dd-58921aa5208a\scratchpad\helper-rules.md`
into the new scratchpad. One builder at a time; a fresh reviewer (sonnet)
per milestone; fixes go back to the builder; key or security fixes are
re-checked by the same reviewer. Helpers never run browser tests: the
conductor runs the milestone's browser files with
`node test.ts --owner-approved tests/<file>.spec.ts ...` in `web/` (one
Chrome, alarm on). While a push runs, the next helper only reads. Push in
the background to a log; then
`cargo build --release --locked -p gateway --bin runvil-gateway`.
**Commit only named paths while a builder is working** (a `git add -A`
once swept a builder's unfinished files into a commit; undone before push).
Sketches draw with scripts: the app's file viewer shows them blank, so
serve them (`.claude/launch.json` "sketches", kept out of git) or tell the
owner to double-click the file. Never run SWAP-IN-NEW-GATEWAY.cmd /
SWITCH-BACK-GATEWAY.cmd or the release exe.

## Waiting for the owner

- Nothing blocking. Still open for later: 12.10's tray fix try; the Stop
  button sketch.
