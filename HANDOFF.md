# Handoff: sprint 20 (dictation) is paused after 20.2; restart it at 20.1 (written 2026-11-29, about 11:30 AM)

Read CLAUDE.md first. **The owner stopped sprint 20 on 2026-11-29 to save
weekly usage (it was at 50%) and restarts it after the weekly reset
(2026-12-04).** The new session is still **sprint 20**: carry on with its
milestone numbers (20.1, 20.3, 20.4, …; 20.2 is done).

Sprint 19 (models and requests) is finished: milestones 19.1 to 19.15, all
pushed with every check passing and a release built.

**The owner's order (2026-11-29):** sprint 20 is **dictation (feature 32),
ported from Vinnie's voice code** (spec D-153, R-95). Then: sprint 21 Gemini
(29a-3), sprint 22 Vinnie's extras (39 Agent tools, plus the General screen
under Settings, decision 622, with the Stop button), sprint 23 the quality
check, sprint 24 the installer (ROADMAP-ORDER.md "Today's sprints").

## Exactly where dictation stands

**No Gateway code has changed yet.** Nothing of dictation is built; the
release build is still sprint 19's (19.15). `not-yet-built.txt` is
unchanged. What exists:

1. **The plan: PLAN-32.md**, accepted, 13 milestones (20.1 to 20.13), with
   "The conductor's rulings" at its top. The owner answered its questions 1
   to 7 (decision 625: yes to every recommendation), so builders never
   choose again. Read the whole file before starting a builder.
2. **Vinnie's files:** exactly R-95's 226 files, at commit 52fd92d, are in
   `C:\Users\cleanroom\Documents\old-gateway-r95\` (outside the repo, never
   committed; if the folder is gone, fetch it again the way
   OLD-GATEWAY-READS.md describes: only those paths, without signing in).
   Helpers read the old code only there and never fetch anything from the
   old Gateway. OLD-GATEWAY-READS.md lists every file and the other
   old-Gateway code those files lean on, which is NOT read (the owner's
   answer: read none). So far only the plan helper and the conductor opened
   old files (listed below); fill the "Read by" column as builders report.
   **When dictation is finished, delete that folder and check it is gone**
   (the owner, 2026-11-29); OLD-GATEWAY-READS.md keeps the record.
3. **Milestone 20.2 is done:** the sketch `sketches/profiles-speech.html`
   (speech models in Profiles) and its lines in
   `sketches/MISSING-FROM-MOCK.md`. It waits for the owner's OK (see
   "Waiting for the owner"). Until then 20.12 builds only the Engines note
   and the API Keys rename.
4. **Next: milestone 20.1** (settings in effect, `speech` and `endpoints`
   in `/admin/status`, the model-list hook, the live route's 400/503, the
   cross-site test; all fresh, no old code needed), then 20.3, 20.4 and on
   in PLAN-32.md's order. The first build the owner can try in Workshop
   comes after 20.10; 20.13 is the real-speech check and the wrap-up.

**Old files opened so far (2026-11-29).** The plan helper, for PLAN-32.md:
every `.rs` under `stt/{whisper-ffi,engine,backend-whisper,api}/src` for its
doc header, constants and greps, and line counts of all 226; read in full or
in large part: `stt/README.md`, the four `Cargo.toml` and `build.rs`, both
`AGENTS.md`; whisper-ffi `lib.rs`, `library.rs`; engine `lib.rs`,
`engine.rs`, `policy.rs`; backend-whisper `lib.rs`, `model.rs`; api `lib.rs`,
`service.rs`, `artifacts.rs`, `generation.rs`, `generation-snapshot.rs`,
`generation-lease.rs`, `status.rs`, `model.rs`, `admission.rs`,
`realtime.rs`, `realtime/` `route.rs`, `query.rs`, `route-errors.rs`,
`registry.rs`, `session.rs`, `wire.rs`, `realtime/session/state.rs` and
`items.rs`, `realtime/wire/client.rs`, `api/tests/it/main.rs`, the
`realtime/*.json` fixtures and `audio/pcm16le-24khz.json`;
`config/src/config/stt.rs` (outline), `whisper_rows.rs`, `whisper_auto.rs`;
`app/tests/it/realtime_stt/authentication.rs` and greps of its siblings;
parts of both workflows. The conductor: the four `Cargo.toml`, the four
`build.rs`, `runner/stt_tests.rs`, the first lines of `whisper_auto.rs` and
`boot_speech_tests.rs`, and greps of imports across all 226.

## The owner's decisions of 2026-11-29 (all recorded where they belong)

- **The `speech` code area** inside the Gateway program is approved for the
  voice code. **The handover point is 80%** of the context, for good
  (CLAUDE.md).
- **This sprint's extra rules:** keep the code as small and simple as the
  spec allows, and each reviewer checks specifically for unnecessary code;
  never wait for the owner (questions go to "Waiting for you"); page parts
  not in the mock are sketched first and built behind the scenes meanwhile;
  check the weekly usage before each milestone and stop safely at 95%.
- **Decision 623, a small page addition, no sketch needed:** Settings >
  Engines gets, below llama.cpp, a short note listing the engines planned
  for later (SGLang, vLLM, AMD's NPU engine), "coming in a later version",
  fitted into the current look; built in 20.12. For the engines sprint
  (33): the list then shows every engine, the ones that can't run on this
  computer greyed out with a short reason (ROADMAP-MENU.md feature 33).
  SPEC-QUESTIONS row 70.
- **Decision 624, a naming change:** Settings > Secrets is renamed **"API
  Keys"** (as Cursor calls the keys for providers); Security's named keys
  stay as they are for now (the owner decides later); the screens are
  otherwise as approved; the routes (`/admin/secrets`) keep their names;
  the address becomes `#/settings/api-keys` (the conductor's call, as
  decision 622 did for General). Built in 20.12, which lists the words and
  the browser tests that read them. SPEC-QUESTIONS row 71.
- **Decision 625:** yes to all seven recommendations of PLAN-32.md's
  questions 1 to 7. For the real-speech check (20.13) the speech files
  (about 0.65 GB) and whisper.cpp's `jfk.wav` may be fetched once into a
  temporary folder that is deleted afterwards (CLAUDE.md's reading list has
  the recording, for tests only).
- **The conductor's two calls (told to the owner):** `/admin/status` gets
  its `endpoints` list whole in 20.1 (S-10.24); quick tests use a scripted
  stand-in for whisper through a test-only switch that release builds
  ignore (`RUNVIL_GATEWAY_TEST_SPEECH_STAND_IN`).
- Still to write as the milestones reach them: SPEC-QUESTIONS rows for
  PLAN-32.md section 5's differences (D5 to D10, D12) and for whether
  Workshop's own fixture files have moved on; the new libraries, named with
  license and reason, once 20.4 and 20.10 add them.

## Done in sprint 19 (build notes in SPRINT-19-BUILDS.md)

- **19.1 (feature 27):** the wrong-key slow-down through the public address;
  the public address unlocked (PLAN-27.md).
- **19.2 (features 4 and 23):** the llama.cpp download tightened like
  cloudflared's.
- **Feature 12, per-model load settings (PLAN-12.md, done):** 19.3
  `extra_args` and `env`; 19.4 batch sizes, memory settings, start refusals;
  19.5 chat templates at load and `POST /admin/validate-chat-template`; 19.6
  `GET /admin/llama/options`; 19.7 load settings on the load route
  (remembered, rolled back; overlapping calls for one model load in turn;
  an unload ends the calls waiting); 19.8 `reload_required` by command line
  and environment, restart on the load route, `load_settings` in the model's
  details; 19.9 the real-model check (14 real tests passed).
- **Feature 14, more chat routes (PLAN-14.md, done):** 19.10 `/tokenize`,
  `/detokenize`, `/props`, `/metrics`, `/slots`, the chat token count; 19.11
  `GET /models`, `/models/load`, `/models/unload`, `version`, the full
  `/health`; 19.12 `/v1/completions` and `/v1/responses` (local and online);
  19.13 `/v1/messages` and its token count, errors in Anthropic's shape;
  19.14 the real-model check (21 real tests passed).
- **19.15 (feature 31):** the two web search leftovers: each result's age and
  Brave's site name, and `extra_snippets=true` (PLAN-31.md, last section).

The owner's answer this sprint: a failed read of llama.cpp's `--help` is not
retried (the spec's "once per program file"); the retry is on LATER.md.

## Left for later sprints (not sprint 20's job unless the owner says so)

- **S-20.14** (Remote's "＋ Add API key" opening Secrets), left from 18.9.
- Partly built after features 12 and 14: see "Left partly built" at the end
  of PLAN-12.md and PLAN-14.md (fitting is feature 13, loading on request 11,
  queue lines 18, pictures 19, sampling 16, tool repair 17, embeddings 21).
- PLAN-14.md question A (owner): S-5.32's field filter needs the public
  Anthropic Messages and OpenAI Responses reference pages, which CLAUDE.md
  doesn't allow; it waits for feature 15 and the owner's OK.
- New LATER.md entries: clearing a remembered chat template with a call
  (19.7); Try it on `/detokenize` (19.10).

## The conductor's calls this sprint (no owner answer needed)

Recorded in the plans' rulings and Done sections; the main ones:
- 19.6: `flags` in the options route is an object, name to description.
- 19.7: overlapping load calls for one model load in turn, each undoing only
  its own settings; an unload ends every call waiting for that model.
- 19.10: a keyless caller naming an online model on `/tokenize`,
  `/detokenize` or `/props` gets 401, never `model_not_local`.
- 19.11: the public address keeps the owner's 18.5 rule for `/health` (key
  needed); `/health`'s model list stops before 60 KiB (C-2.2); `GET /models`
  shows each public name once.
- 19.12/19.13: Responses streams end well at `response.completed`,
  `.incomplete` or `.failed`, Messages streams at `message_stop`.
- 19.13: the token count's picture swap works by shape, in every turn,
  `system` and nested block lists.
- SPEC-QUESTIONS.md rows 64 to 69 carry these to the spec side.

## How the conductor works (keep doing this)

- **Helper rules:** `HELPER-RULES.md` in the repo root (sprint 20's, with
  the R-95 rules and the reviewers' "unnecessary code" list). Give every
  helper that file's path first. A copy and `push.sh` are also in sprint
  20's scratchpad, which may be gone by the restart:
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\c1cf0170b4415f4d\10f8a8f2-6ae6-462b-8831-6395a53150aa\scratchpad\`.
  If it is, write `push.sh` again in the new scratchpad: `set -e`, `cd` to
  the repo, then in order `cargo clippy -p gateway --release --all-features
  -- -D warnings`, `git push origin main`, `cargo build --release --locked
  -p gateway --bin runvil-gateway`, each announced with an
  `=== <step> (<time>)` line, and a last `=== ALL-DONE`. Also keep doing:
  run `npm run test:unit` after any route change
  (`web/tests/try-it-guard.test.ts` lists every route's Try it verdict);
  keyless routes go in `tests/access.rs`'s `keyless` list; any loading or
  `llama/` change runs the whole `llama` and `models` conformance files; a
  builder that changes what an existing route answers names the browser
  test files that read it.
- push.sh runs the pre-push hook (every check in CLAUDE.md), the release
  clippy, `git push origin main` and the release build. Run it in the
  background to a log; read its `=== `, `Summary [`, `  passed (`, `FAIL [`,
  `all checks` and `main -> main` lines (exit 0 even if the push fails).
- One builder at a time; it plans read-only while a push runs and builds on
  "push done"; a fresh reviewer (sonnet) per milestone; fixes go back to the
  same builder; security fixes re-checked by the same reviewer; real-model
  checks run alone. The conductor runs the browser tests a builder names
  (`node test.ts --owner-approved tests/<file>.spec.ts` in `web/`).
- Pace: about one milestone an hour; this sprint's three push failures were
  each one old test that a new route changed (all fixed, rules added).
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## Waiting for the owner

1. **The sketch of speech models in Profiles**
   (`sketches/profiles-speech.html`): the owner's OK, and its four
   questions, each with the recommendation: (1) the card's tag says plain
   "speech"; (2) the roles read "Fast: types while you speak" and
   "Accurate: corrects afterwards", with the file's words `interim` and
   `final` small beside; (3) ticking an accurate model with no fast one
   ticks nothing and shows a hint; (4) ticking a second fast (or accurate)
   model takes the other one's place, with a line saying so.

Open for the spec side (no answer needed): SPEC-QUESTIONS rows 57 to 71. To
pass on: REPORT-TO-OTHERS.md row 5 (a misleading comment in the Harness
client).
