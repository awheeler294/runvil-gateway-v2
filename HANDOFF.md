# Handoff: start sprint 18 (written 2026-11-27, end of sprint 17)

Read CLAUDE.md first. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md): section "Today's sprints (the owner's
plan, 2026-11-27)" gives the themed sprints 18 to 22; the item numbers
behind them are in "The order from 2026-11-26". Number the next sprint's
milestones **18.1, 18.2, …**, each naming its feature. Start a new
build-notes file, SPRINT-18-BUILDS.md, in the style of
[SPRINT-17-BUILDS.md](SPRINT-17-BUILDS.md).

## Sprint 17 in short (visible screens; all pushed, every check passing)

- 17.1 to 17.3: **Try it** on the API page and /docs (PLAN-TRY-IT.md,
  decisions 540 to 571): reading requests, then changing requests with
  "Are you sure?" (red for Apply, unload, clearing caches, removing files),
  then requests that change no settings (chats sent whole, 300 s). A key
  typed into a body is refused twice (page and sender).
- 17.4 to 17.7: **feature 28, Logs and the request monitor** (PLAN-28.md,
  decisions 572 to 607): log routes (list, read, follow, ZIP export,
  cookie-only from this computer), keys hidden in every line and in model
  server logs as written, the request monitor (last 50 chats in memory),
  speed lines every 10 s, the Logs screen with its Requests tab, and "Open
  its log" links from failed loads.
- 17.8: **Profiles as its own menu item** (PLAN-PROFILES.md, decisions 608
  to 614); old bugs #27, #28, #30 pass.
- 17.9: **the demo for Vinnie**, sketches/gateway-demo.html: the real page with made-up data, built by `node sketches/demo/build.ts` (sketches/demo/README.md); web/tests/demo-privacy.test.ts fails the unit tests if anything private gets in. Rebuild it when screens change.
- Real bugs found and fixed on the way: whole chat replies lost their
  Content-Length through the monitor (17.5); masking keys was quadratic on
  long lines (17.4).
- Spec questions added: rows 57 (Try it vs S-20.5), 58 (counting cut log
  lines), 59 (the restart notice vs S-20.21).
- KNOWN-PROBLEMS.md: a Try it browser test failed once in 17.8's push; the
  cause was a real page bug (a redraw lost what was being typed), fixed and
  reviewed the same day (sprint 17 follow-up).

## Next (sprint 18, security)

PLAN-27.md is written (milestones 18.1 to 18.9). Its "Conductor's notes"
hold 18.1's detailed plan, ready to build.
1. **18.1** security headers and the allowed-websites list, then 18.2 to
   18.4 (named keys, key scopes, stage keys and the change log) as
   PLAN-27.md says; 18.1+18.2 and 18.3+18.4 may share a push.
2. 18.5 to 18.9 depend on the owner's answers below (18.6 needs question 3,
   the tunnel area question 4, the screens the sketch).
3. **A sketch first:** sketches/settings-secrets-security.html (what it must
   show is in PLAN-27.md); a sketch helper may draw it beside a builder.
Then sprints 19 to 22 as ROADMAP-ORDER.md lists them.

## How the conductor works (keep doing this)

- Helper rules and the push script: copy `helper-rules.md` and `push.sh`
  from the shared notes folder
  `C:\Users\cleanroom\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_8bbc303f-167f-4c1d-9d5a-28af70de52e8\`
  into the new scratchpad, and change "sprint 17"/"17.N" in the rules to
  the new sprint. Sprint 17 added one rule (keep it): after any web/src
  change, run `npm run build` in web and `cargo xtask web-check` last.
- The pre-push hook runs every check in CLAUDE.md; push.sh adds the
  release clippy, `git push origin main` and the release build. Run it in
  the background to a log; read its `===`, Summary, `passed (`, `FAIL [`
  and `all checks` lines.
- One builder at a time; a fresh reviewer (sonnet) per milestone; fixes go
  back to the builder; key or security fixes are re-checked by the same
  reviewer. While a push runs, the next builder only reads and plans, and
  waits for "push done". A small screen can be planned and built by one
  helper (plan, stop, "push done", build).
- The conductor runs the browser tests each builder names
  (`node test.ts --owner-approved tests/<file>.spec.ts ...` in `web/`, one
  Chrome, alarm on), plus nearby screens' tests when shared parts change.
- Tell builders to run the whole of the related outside test files
  (config, online, online_anthropic, models, requests, logs, page): a
  narrow run missed a real failure in 17.5.
- Merge a large plan's parts into fewer milestones to save push rounds
  (each push takes about 20 minutes).
- Before each milestone check weekly usage
  (`mcp__ccd_session_mgmt__get_usage`); stop safely at 95% (the owner,
  2026-11-27). Hand over at 80% of context (the owner, 2026-11-27).
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## Waiting for the owner (from PLAN-27.md, recommendation first)

1. Settings > Security holds the allowed websites and the public address;
   trust and home-network settings stay under Gateway. Recommend yes.
2. A named-keys screen now, on Security (it was on the later list,
   decision 409). Recommend yes.
3. May a builder read Cloudflare's public cloudflared release page and its
   quick-tunnel docs (file names, checksum, the address line only)?
   Recommend yes; 18.6 waits on it.
4. A new code area `tunnel` for the public address. Recommend yes.
5. The identity proof with "trust programs on this computer" off: S-3.2 and
   S-3.17 disagree. Recommend keyless from this computer always, plus a
   SPEC-QUESTIONS line.

Open for the spec side (no answer needed): SPEC-QUESTIONS rows 57 to 59.
Decision 579 was built as recommended (the request monitor hides known
keys by exact value; other prompt text stays as written).
