# Handoff: continue sprint 19 at 19.4 (written 2026-11-28, about 6:45 PM; the owner stopped the day session after 19.3)

Read CLAUDE.md first. This is still **sprint 19** (models and requests):
carry on with milestones **19.4, 19.5, …**, each naming its feature, and
add each build note to [SPRINT-19-BUILDS.md](SPRINT-19-BUILDS.md). The
owner's instructions for sprint 19 (still in force): never wait for the
owner, save questions for the "Waiting for you" list and keep going with
what doesn't depend on them; page parts not in the mock get a sketch first
and are built behind the scenes meanwhile; hand over at 80% of context;
check weekly usage before each milestone and stop safely at 95%. When
sprint 19 is done: a release build, a short summary with milestone numbers,
simple steps for the owner to try what's new, HANDOFF.md updated for sprint
20, and the "Waiting for you" list; then stop.

## Done in sprint 19 so far (all pushed, every check passing, release built)

- **19.1 (feature 27):** the wrong-key slow-down through the public address
  (plan and Done in [PLAN-27.md](PLAN-27.md)): 5 refused keys in 10 minutes
  lock a caller (CF-Connecting-IP, IPv6 by /64), 429 `too_many_wrong_keys`
  with Retry-After, doubling up to 60 minutes, at most 10,000 callers,
  emptied when the public address stops. The 18.8 lock is gone
  (`tunnel/locked.rs` and the test unlock deleted); the page's switch is
  live and S-20.25's tray message is back. Demo rebuilt.
- **19.2 (features 4 and 23):** the llama.cpp download tightened like
  cloudflared's (`llama/github/trust.rs`): `RUNVIL_GITHUB_API_URL` only on
  loopback, at most 5 redirects, only https GitHub hosts, a file listed
  elsewhere refused before it downloads; checksum unchanged.
- **Feature 12 planned:** [PLAN-12.md](PLAN-12.md), six build milestones
  (19.3 to 19.8) and a real-model check (19.9), with the conductor's four
  rulings at its top.
- **19.3 (feature 12):** a model's `extra_args` (last, winning; each of the
  Gateway's own options left out when they set it) and `env` (S-11.23's
  order; `CUDA_VISIBLE_DEVICES=-1` for `gpu_layers = 0` unless `env` sets
  it, S-11.6 literally) reach the model server; env values hidden in debug
  output. Done section in PLAN-12.md.

## What's left in sprint 19, in order

1. **19.4 (feature 12): batch sizes, memory mapping and start refusals**
   (PLAN-12.md "19.4"). Planned but **not started, no files changed**. The
   stopped builder's plan, approved by the conductor:
   - `LocalModel` keeps `n_batch`, `n_ubatch`, `ctx_checkpoints`,
     `cache_ram`, `memory_mapping`; `[local] pin_in_memory` and
     `reserve_ram` read into Settings, held by the Loader, replaced at apply
     (`effects.rs`).
   - New `llama/options/batch.rs` (S-11.9): batch = largest of `n_batch`, 2
     and the slots (`parallel`; else `-np` in `extra_args`; else 4, or 1
     when the help lacks `--kv-unified`, ruling 4); `--ctx-checkpoints`,
     else `--swa-checkpoints`, else an info line; `--cache-ram` or an info
     line; an unread help counts as having them.
   - New `llama/options/memory.rs` (S-11.10 without its card branches).
     **Condition set by the conductor:** removing options from the model's
     `extra_args` or dropping `LLAMA_ARG_*` variables only where the spec
     says so in words (cite the line); otherwise the 19.3 rule (leave the
     Gateway's own option out, keep the user's).
   - S-11.17: `llama/output.rs` finds the refusal lines, `server.rs` uses
     them on exit; the fake gets `Start.refuse_at_start`.
   - Tests inside plus a new conformance file `tests/models/load_settings.rs`.
   - The stopped builder left uncompiled, untested drafts (a sketch only)
     in this session's scratchpad `draft\` folder (path below): memory.rs,
     batch.rs, refusal.rs, memory-tests.rs, refusal-tests.rs,
     load_settings.rs. Its open points: the option names `-ctxcp` and
     `-cram` are from memory, unconfirmed; with `parallel` left out the
     batch also counts slots set by `-np` in `extra_args`; S-11.17's message
     has no `model "<name>":` prefix, exactly as the spec writes it.
2. **19.5 to 19.8 (feature 12):** chat templates at load; `GET
   /admin/llama/options`; load settings on the load route; `reload_required`
   by command line and the model's `load_settings` (PLAN-12.md, one section
   each).
3. **19.9 (feature 12): the real-model check**, alone, never with quick
   tests (PLAN-12.md "19.9"; the pinned llama.cpp download, under 3 GB,
   into a temporary folder).
4. **Feature 14, more chat routes:** not planned yet. Plan it first with a
   planning helper (the Plan agent, read-only) the way PLAN-12.md was made:
   ROADMAP-MENU.md "### 14.", spec section 4 (S-4.2 to S-4.19), S-5.16,
   S-5.31, S-5.32, and the partly-built lines for S-4.1, S-4.3, S-4.15,
   S-4.18, S-5.16 in not-yet-built.txt. Probably 3 to 4 milestones; flag
   any screen not in the mock (sketch first).
5. **The two web search leftovers (7e, feature 31):** S-23.9's age and site
   name from Brave's answer (decision 531 allows reading Brave's one page on
   web result fields for those two field names), and asking Brave with
   `extra_snippets=true` (decision 531). Check decision 531 in
   OVERNIGHT-DECISIONS.md and the S-23.9 line in not-yet-built.txt first.
6. **S-20.14** (Remote's "＋ Add API key" opening Secrets), left from 18.9,
   if time allows.
7. The end of sprint 19 as the owner asked (top of this file).

## How the conductor works (keep doing this)

- Helper rules and the push script for sprint 19 are in this session's
  scratchpad:
  `C:\Users\CLEANR~1\AppData\Local\Temp\claude\c1cf0170b4415f4d\aa95815a-d3d2-41a4-a6cd-36b672d36f51\scratchpad\`
  (`helper-rules.md`, already saying sprint 19, and `push.sh`). Copy both
  into the new scratchpad. If that folder is gone, the sprint 18 copies are
  in the shared notes folder
  `C:\Users\cleanroom\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_8bbc303f-167f-4c1d-9d5a-28af70de52e8\`
  (change "sprint 18"/"18.N" to 19).
- push.sh runs the pre-push hook (every check in CLAUDE.md), the release
  clippy, `git push origin main` and the release build. Run it in the
  background to a log and read its `=== `, `Summary [`, `  passed (`,
  `all checks` and `main -> main` lines (it reports exit 0 even when the
  push fails: check for the `->` line).
- One builder at a time; a fresh reviewer (sonnet) per milestone; fixes go
  back to the same builder (SendMessage); security fixes re-checked by the
  same reviewer. While a push runs, the next builder only reads and plans
  ("push done" releases it). Builders run `cargo doc` -D warnings last.
- The conductor runs the browser tests a builder names (`node test.ts
  --owner-approved tests/<file>.spec.ts ...` in `web/`, one Chrome; the
  alarm is built in: `web/CHROME-ALARM.txt` appears only if it goes off).
  Rebuild the demo (`node sketches/demo/build.ts`) with every screen change.
- Pace today: about one milestone an hour, about 5% of context each.
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## Conductor's calls this sprint (no owner answer needed)

- Feature 12 rulings 1 to 4 (PLAN-12.md): layers in `extra_args` mean no
  Gateway layer or `--fit` options; S-10.5 to S-10.7's load-settings parts
  built in 12; the `--help` retry not built (question below); S-11.9's
  batch uses `default_parallel_slots` when `parallel` is left out.
- 19.3: `-fa`/`--flash-attn` with off/disabled/false/0 counts as off.
- 19.2: S-13.3 stays partly built in not-yet-built.txt until S-13.1's part
  ("never a program in another app's folder") is built.
- 19.1: kept the plan's "drop the entry touched longest ago" at 10,000
  callers, even if it is still locked (needs 10,000 distinct addresses).

## Waiting for the owner

- Retrying a failed read of llama.cpp's `--help`: the spec reads it once per
  program file, so a failed read stays failed until the program changes.
  Recommendation: keep the spec as is and leave the retry on the "later"
  list (LATER.md).

Open for the spec side (no answer needed): SPEC-QUESTIONS rows 57 to 63.
