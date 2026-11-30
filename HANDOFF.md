# Handoff: sprint 20 (dictation) is finished; sprint 21 (Gemini) is under way (written 2026-11-29, about 9:20 PM)

Read CLAUDE.md first. **Dictation (feature 32) is finished**: milestones
20.1 to 20.13, all pushed with every check passing, a release build made
at 9:13 PM (`target\release\runvil-gateway.exe`). The owner's plan for
tonight (decision 627, ROADMAP-ORDER.md): after sprint 20's checkpoint,
carry straight on in the same session with **sprint 21, Gemini (29a-3)**:
Google's own format, including streaming and tools, then adding it on the
Remote page; milestones 21.1, 21.2, …; code kept small, reviewers check
for unnecessary code; stop at 70% weekly usage; work until about 7 AM, no
new milestone after 6 AM; by morning a release build, a summary of both
sprints, HANDOFF.md and the "Waiting for you" list.

After sprint 21: sprint 22 Vinnie's extras (39 Agent tools, plus the
General screen under Settings, decision 622, with the Stop button), sprint
23 the quality check (decision 628: the old bugs' third check is dropped;
the final check before release stays), sprint 24 the installer
(ROADMAP-ORDER.md "Today's sprints").

## Sprint 21, Gemini: where it stands

- **The plan: PLAN-29a-3.md**, with "The conductor's rulings" at its top.
  Three milestones: 21.1 the translation (request, reply, stream, stream
  errors) as plain functions with inside tests; 21.2 chats reach Gemini
  end to end with the `x-goog-api-key` header, a fake Gemini, outside
  tests, a build to try; 21.3 Gemini on the Remote page in Google's own
  format (already in the mock and the approved sketch), a browser test and
  the release build.
- Question 1 is answered by the owner's own words (decision 627): the
  Remote page adds Gemini in Google's own format. Questions 2 and 3 wait
  for the owner; builders follow the recommendations meanwhile.
- Google's own Gemini documentation is not on CLAUDE.md's reading list:
  work from the spec only; gaps are questions for the owner.

## Done in sprint 20, dictation (build notes in SPRINT-20-BUILDS.md)

- **20.1:** speech settings in effect; `speech` and the `endpoints` list in
  `/admin/status`; the model-list hook; `GET /v1/realtime`'s bare 400/503
  behind the key or the page's sign-in.
- **20.2:** the sketch of speech models in Profiles (approved, decision 626).
- **20.3:** which speech runtime build suits this computer (seven builds,
  the `auto` choice; old bug runvil-gateway#21).
- **20.4:** Vinnie's whisper.cpp binding and speech engine (libloading, ISC).
- **20.5:** the whisper back end, the runtime holder, the debug-only
  stand-in for quick tests.
- **20.6:** getting the speech files and loading at start (first half of
  runvil-workshop#16); other tasks now clear only their own progress text.
- **20.7, 20.8:** Vinnie's sound handling, splitting at pauses, text logic,
  a take's state and the accurate passes.
- **20.9:** the live connection's events, exactly as Workshop's own five
  fixture files (checked identical to Workshop's master, read anonymously).
- **20.10:** the live session and route (WebSocket, axum's `ws`, 24 MiB
  messages, 8 sessions, a stop closes them with 1001), Vinnie's 9 replays
  give his saved results unchanged, outside tests (second half of
  runvil-workshop#16).
- **20.11:** `/admin/stt-models` (E-1.13); old bug runvil-gateway#29's plain
  refusal.
- **20.12:** the page: speech models in Profiles (as the approved sketch),
  the Engines note (decision 623), Settings > Secrets renamed "API Keys"
  (decision 624, `#/settings/api-keys`).
- **20.13:** the real-speech check: whisper.cpp on the processor with the
  two recommended models transcribed jfk.wav ("And so, my fellow
  Americans, ask not. What your country can do for you. Ask what you can do
  for your country."), ready in 13 s, `/health` 3 ms at worst during a
  30-second append. The downloaded files were deleted afterwards.

The conductor's calls during the build are in PLAN-32.md's rulings
("The conductor's calls during the build"); the spec side's rows are
SPEC-QUESTIONS 72 to 82 (80 settled). Old bugs: ISSUES-SURVEY.md now has
16 passing, 5 waiting. New on LATER.md: a wrong required value also says
"missing"; a vocabulary word seen in the fast text; the parts of Vinnie's
code left out. KNOWN-PROBLEMS.md: two tests that failed once (both fixed).

**Vinnie's files:** every old file opened is in OLD-GATEWAY-READS.md
("Read by"). The copy in `C:\Users\cleanroom\Documents\old-gateway-r95\`
should now be deleted, but the session's safety check blocked the
conductor's delete: it waits for the owner (below). No session reads it.

## How the conductor works (keep doing this)

- **Helper rules:** `HELPER-RULES.md` in the repo root. Give every helper
  that file's path first. `push.sh` is in this session's scratchpad
  (`C:\Users\CLEANR~1\AppData\Local\Temp\claude\3758c12ffbc5a658\879af7e9-4960-4e28-b4af-8a06e01f3b9b\scratchpad\`);
  if it is gone, write it again: `set -e`, `cd` to the repo, then in order
  `cargo clippy -p gateway --release --all-features -- -D warnings`,
  `git push origin main`, `cargo build --release --locked -p gateway --bin
  runvil-gateway`, each announced with an `=== <step> (<time>)` line, and
  a last `=== ALL-DONE`. It runs the pre-push hook (every check in
  CLAUDE.md). Run it in the background to a log; read its `=== `,
  `Summary [`, `  passed (`, `FAIL [`, `all checks` and `main -> main`
  lines.
- One builder at a time; it plans read-only while a push runs and builds
  on "push done"; a fresh reviewer (sonnet) per milestone, also for
  unnecessary code; fixes go back to the same builder; real-model checks
  run alone. The conductor runs the browser tests a builder names
  (`node test.ts --owner-approved tests/<file>.spec.ts` in `web/`).
- Also: `npm run test:unit` after any route change; keyless routes go in
  `tests/access.rs`'s `keyless` list; any loading or `llama/` change runs
  the whole `llama` and `models` conformance files; always `cargo test -p
  xtask` (browser test titles count for the spec-ID check: 20.12's push
  failed once on this).
- Workshop's code (cppalliance/runvil-workshop) is public: it can be read
  anonymously (a shallow clone into the scratchpad, deleted afterwards).
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## Waiting for the owner

1. Delete the folder `C:\Users\cleanroom\Documents\old-gateway-r95` by hand
   (Vinnie's copy; dictation is finished; the session's safety check
   blocked my delete). Recommended: delete it; OLD-GATEWAY-READS.md keeps
   the record.
2. Gemini question 2 (PLAN-29a-3.md): leave out a message with empty text,
   as for Anthropic? Recommended: yes.
3. Gemini question 3: read the name of Google's stream error from its
   `status` field? Recommended: yes, and the spec side confirms.

Open for the spec side (no answer needed): SPEC-QUESTIONS rows 57 to 82.
To pass on: REPORT-TO-OTHERS.md row 5.
