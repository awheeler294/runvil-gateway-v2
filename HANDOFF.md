# Handoff: sprint 22 (the installer, then the share kit) is finished; sprint 23 (page structure and state ownership) is next (written 2026-11-30, updated 2026-12-01)

Read CLAUDE.md first. **Sprint 22 is finished**: 22.1 and 22.2 (the
installer), then the owner's change (2026-11-30): the owner prefers the two
double-click files, so the installer is on LATER.md (code and tests kept,
nothing deleted) and **22.3 made the share kit**: `cargo xtask share-kit`
makes `target\share\Runvil-Gateway-Share-Kit.zip` with its `.sha256`
(made 2026-11-30, 11:38 AM; SHA-256 and sending steps in
SPRINT-22-BUILDS.md). The owner chose not to send it (2026-11-30); it
stays as it is.

## Done in sprint 22, the installer (PLAN-SWAP-INSTALLER.md, "Sprint 22 additions", "Done: 22.1", "Done: 22.2")

- **22.1 (the owner's decision 634):** putting the new Gateway in also
  keeps `Switch-Runvil-Gateway.exe` (the installer itself) in the Runvil
  folder, so switching either way any time needs no download or reinstall;
  only a recognised installer file of another build is ever replaced. The
  program's own folder is searched second (after a dragged folder). Every
  box starts with "In use now: …" (results show the state after the run).
- **22.2 (was 16.32):** `cargo xtask swap-installer` builds the release
  Gateway and installer, refuses a Gateway without the mark, appends it
  with the GW02 footer (one copy of the format: xtask uses the installer
  crate's own code), writes the file and its `.sha256` under `.tmp` names
  first.
- **22.3 (the share kit, PLAN-SWAP-INSTALLER.md "Sprint 22: the share
  kit"):** one zip with the new Gateway, the kit's own SWAP-IN-NEW-GATEWAY.cmd
  and SWITCH-BACK-GATEWAY.cmd (in `crates/xtask/share-kit/`; they use the
  Gateway beside them and `%LOCALAPPDATA%\Runvil`, and stop plainly if
  Runvil isn't there), READ-ME-FIRST.txt and SHA256SUMS.txt. Review fixes:
  paths with `(`, `)` or `&` work; after a Runvil update, swapping again
  keeps the updated Runvil Gateway as the one to go back to, and switching
  back just says Runvil's own is in use (the swap mark decides; also fixed
  in the root .cmd files).
- The root .cmd files stay, with their tests (the owner, 2026-11-30).

**Next: sprint 23, page structure and state ownership (the owner,
2026-12-01; after Friday's usage reset, in a fresh session;
ROADMAP-ORDER.md, "Sprint 23"):** about 8 to 10 milestones, numbered 23.1
on. The page: one-way imports checked for every import; loose shared
variables moved into services; replies read with the types made from the
Rust side; a shared clean-up helper every screen uses, with a check. The
server: write the state-ownership rule down, add a check for it, and find
out whether Apply and switching profiles can write the same settings file
at the same time (profiles write the state file under their own lock); if
they can, fix it with a failing test first.
- **Then sprint 24, matching the old Gateway:** first the sketch of
  Settings > General with the Stop button (update
  `sketches/stop-button.html`) shown to the owner, who approves it
  separately before that screen is built; then 11 Loading and unloading,
  the rest; 21 Embeddings and rerank; 15 Request clean-up; the command
  queue's two cancel routes (S-18.36); last the General screen.
- **Then the rest of the old Gateway's features (sprints 25 to 28),
  before anything new from the spec (decision 632):** chat answers (16,
  17, 18); downloads (23, 24); graphics cards (13); pictures and helper
  models (19, 20). Their roughly 50 items the old Gateway didn't have are
  built with their feature (the owner, 2026-12-01).
- **Then the new parts of the spec (sprints 29 and 30):** online extras
  and the page's rest (30 with 34b, 35's rest, 36); other engines and the
  spec's "later" items (33, 42).
- **Then Vinnie's extras (sprint 31):** 39 Agent tools with the rest of
  the admin API; the MCP client once the spec specifies it.
- **Waiting until the owner has talked to Andrew (confirmed 2026-12-01):**
  40 Linux and macOS, 41 releases and last checks, the old bugs' final
  check.

**Gemini (the owner, 2026-11-30, decision 630):** keep leaving out a
message with empty text, and keep reading Google's stream error name from
its `status` field; the spec side confirms (SPEC-QUESTIONS row 84).

## Done in sprint 21, Gemini (build notes and try-it steps in SPRINT-21-BUILDS.md)

The plan is PLAN-29a-3.md (its rulings and "Done" sections).
- **21.1:** the Gemini translation (request with schema cleaning, reply,
  stream, errors inside the stream); the parts shared with Anthropic moved
  to `chat/online/shapes.rs`.
- **21.2:** chats reach Gemini end to end; the key only in
  `x-goog-api-key`, never in `Authorization` or the address; a model name
  whose dot segments would leave `<base>/models/` is refused before
  anything is sent (502 `upstream_connect`); the fake provider's Gemini
  mode; outside tests (`tests/online_gemini.rs`).
- **21.3:** Google Gemini on the Remote page in Google's own format
  (decision 627); a Gemini connection saved earlier the OpenAI way keeps
  working (decision 449); `supported.gemini` is now `gemini`.

Question 1 was answered by the owner's own words (decision 627); questions
2 and 3 are built as recommended and wait for the owner. Spec-side rows:
SPEC-QUESTIONS 83 to 85. Google's own documentation is not on the reading
list and no real Google key was used: the owner's try is the first check
against Google itself.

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
is kept (the owner, 2026-11-30, decision 631): never delete it. The R-95
rules still apply to it (dictation only).

## How the conductor works (keep doing this)

- **Helper rules:** `HELPER-RULES.md` in the repo root. Give every helper
  that file's path first. `push.sh` is in this session's scratchpad
  (`C:\Users\CLEANR~1\AppData\Local\Temp\claude\d730821d73f84392\0bd25666-9e9a-4774-b3ac-e771bbc662fb\scratchpad\`);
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
  exe, the share kit's .cmd files, or the swap-installer program outside
  their tests. Making the zip (`cargo xtask share-kit`) is fine.

## Waiting for the owner

1. The Settings > General sketch with the Stop button, at the start of
   sprint 24: the owner approves it separately before that screen is
   built.
2. Where Linux and macOS, releases and the last checks go (after the
   owner talks to Andrew).
3. Sprint 23 starts after Friday's usage reset, in a fresh session.

Settled 2026-12-01: page-structure sprint first, as 23; server risks 1 and
2 in it; the roughly 50 items with their feature. Settled 2026-11-30: the
share kit is not sent.

Open for the spec side (no answer needed): SPEC-QUESTIONS rows 57 to 85.
To pass on: REPORT-TO-OTHERS.md row 5.
