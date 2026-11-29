# Handoff: sprint 19 is done; sprint 20 starts fresh (written 2026-11-29, about 8:30 AM)

Read CLAUDE.md first. Sprint 19 (models and requests) is finished: milestones
19.1 to 19.15, all pushed with every check passing and a release built. The
owner starts **sprint 20** (Vinnie's extras: 39 Agent tools, plus the Gateway
screen under Settings, renamed "General" by decision 622, with the Stop
button; ROADMAP-ORDER.md "Today's sprints") in a new session. Number its
milestones 20.1, 20.2, …, each naming its feature, with build notes in a new
SPRINT-20-BUILDS.md.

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

- Helper rules and the push script are in this session's scratchpad:
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\48ab2436f134f3cc\9587626b-57ff-4dce-8862-dc00a3995764\scratchpad\`
  (`helper-rules.md`, which says sprint 19, and `push.sh`). Copy both into
  the new scratchpad and change "sprint 19"/"19.N" to 20. If that folder is
  gone, older copies are in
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
