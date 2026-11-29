# Handoff: sprint 20 (dictation) is under way (started 2026-11-29, about 9 AM)

Read CLAUDE.md first. Sprint 19 (models and requests) is finished: milestones
19.1 to 19.15, all pushed with every check passing and a release built.

**The owner's order change (2026-11-29):** sprint 20 is **dictation
(feature 32), ported from Vinnie's voice code** (spec D-153, R-95). Then:
sprint 21 Gemini (29a-3), sprint 22 Vinnie's extras (39 Agent tools, plus
the General screen under Settings, decision 622, with the Stop button),
sprint 23 the quality check, sprint 24 the installer (ROADMAP-ORDER.md
"Today's sprints"). Milestones are 20.1, 20.2, …, each naming its feature,
with build notes in SPRINT-20-BUILDS.md. The plan is PLAN-32.md.

## Sprint 20 so far

- **Vinnie's files:** exactly R-95's 226 files, at commit 52fd92d, are in
  `C:\Users\cleanroom\Documents\old-gateway-r95\` (outside the repo, never
  committed). Helpers read the old code only there and never fetch anything
  from the old Gateway. OLD-GATEWAY-READS.md lists every file, and the
  other old-Gateway code those files lean on, which is NOT read (the
  owner's answer, 2026-11-29: read none). **When dictation is finished,
  delete that folder** (the owner, 2026-11-29); OLD-GATEWAY-READS.md keeps
  the record.
- **The owner's other answers (2026-11-29):** one new code area, `speech`,
  inside the Gateway program is approved for the voice code; the handover
  point is 80% of the context for good (CLAUDE.md changed).
- **This sprint's extra rules (the owner, 2026-11-29):** keep the code as
  small and simple as the spec allows, and each reviewer checks specifically
  for unnecessary code; never wait for the owner (questions go to "Waiting
  for you"); page parts not in the mock are sketched first and built behind
  the scenes meanwhile; check the weekly usage before each milestone and
  stop safely at 95%.
- **The owner's decision 623 (2026-11-29), a small page addition, no sketch
  needed:** Settings > Engines gets, below llama.cpp, a short note listing
  the engines planned for later (SGLang, vLLM, AMD's NPU engine), "coming in
  a later version", fitted into the current look. Build it with the next
  milestone that touches the page. For the engines sprint (33): the list
  then shows every engine, the ones that can't run on this computer greyed
  out with a short reason (ROADMAP-MENU.md feature 33). SPEC-QUESTIONS row 70.
- **The owner's decision 624 (2026-11-29), a naming change:** Settings >
  Secrets is renamed **"API Keys"** (as Cursor calls the keys for
  providers): the menu item, the heading and every place the page says
  "Secrets" for that screen, links to it included. Security's named keys
  stay as they are for now (the owner decides later). The screens are
  otherwise as approved; the routes (`/admin/secrets`) keep their names.
  Build it with the next milestone that touches the page. SPEC-QUESTIONS
  row 71.
- **The owner's decision 625 (2026-11-29):** yes to all seven
  recommendations of PLAN-32.md's questions 1 to 7 (they are written out in
  its "conductor's rulings"); for the real-speech check (20.13) the speech
  files and whisper.cpp's `jfk.wav` may be fetched once into a temporary
  folder that is deleted afterwards (CLAUDE.md's reading list has the
  recording, for tests only).
- Milestones done: none yet (see SPRINT-20-BUILDS.md once it exists).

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

- Helper rules and the push script are in sprint 20's scratchpad:
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\c1cf0170b4415f4d\10f8a8f2-6ae6-462b-8831-6395a53150aa\scratchpad\`
  (`helper-rules.md`, which says sprint 20 and holds the R-95 rules, and
  `push.sh`). Copy both into the new scratchpad and change the sprint
  number. If that folder is gone, sprint 19's copies are in
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\48ab2436f134f3cc\9587626b-57ff-4dce-8862-dc00a3995764\scratchpad\`
  and older ones in
  `C:\Users\cleanroom\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_8bbc303f-167f-4c1d-9d5a-28af70de52e8\`;
  then add this sprint's rules by hand: run `npm run test:unit` after any
  route change (`web/tests/try-it-guard.test.ts` lists every route's Try it
  verdict); keyless routes go in `tests/access.rs`'s `keyless` list; any
  loading or `llama/` change runs the whole `llama` and `models` conformance
  files; the related files list includes `serving`, `access`, `routes`; a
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

Nothing waiting for the owner. Open for the spec side (no answer needed):
SPEC-QUESTIONS rows 57 to 69. To pass on: REPORT-TO-OTHERS.md row 5 (a
misleading comment in the Harness client).
