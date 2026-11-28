# Handoff: start sprint 19 (written 2026-11-28, end of the night run; sprint 18 complete)

Read CLAUDE.md first. Number the next sprint's milestones **19.1, 19.2, …**,
each naming its feature; start SPRINT-19-BUILDS.md in the style of
SPRINT-18-BUILDS.md. The order of work is
[ROADMAP-ORDER.md](ROADMAP-ORDER.md) ("Today's sprints"; sprint 19 now
starts with two items of the owner's, see below). Build notes:
[SPRINT-18-BUILDS.md](SPRINT-18-BUILDS.md). Plan and every Done section:
[PLAN-27.md](PLAN-27.md), including the owner's decisions 620 and 621 and
the kept plan for 19.1 at its end.

## Sprint 18 in short (security; all pushed, every check passing)

- Sketch: sketches/settings-secrets-security.html, approved (decision 620).
- 18.1: the four security headers on every answer; allowed websites
  (`server.cors_origins`: preflight, ACAO, never the cookie or keyless).
- 18.2: named keys (`/admin/api-keys`, hashes only in api-keys.toml) and
  the identity proof (`POST /admin/identity`, keyless from this computer).
- 18.3: scopes read/stage/admin checked at the gate; `last_used_at`;
  `x-scope` in OpenAPI. 18.4: a stage key never sends a key, its
  connections wait with `needs_secret`; the change log names named keys;
  a stage key reverts only its own changes.
- 18.5 and 18.6: the public address (new area `tunnel`): cookie-only to turn
  on, key-first public listener, cloudflared downloaded from GitHub hosts
  only, checksum re-checked before each start, job object.
- 18.7: the page's services for Secrets and Security (no screen).
- 18.8: the public address LOCKED for everyone until the wrong-key
  slow-down exists (decision 621); tests unlock it only through
  `RUNVIL_TEST_UNLOCK_PUBLIC_ADDRESS`, read in debug builds only.
- 18.9: Settings > Secrets, visible; the demo rebuilt (banner "Demo with
  Mock Data", white, no orange strip: the owner).
- 18.10: Settings > Security, visible: allowed websites, the public address
  (shown locked; `PUBLIC_ADDRESS_LOCKED` in web/src/services/security.ts,
  which also refuses a turn-on request), named keys (shown once, revoke asks
  first). The demo rebuilt; its planned "Gateway" item renamed "General"
  (decision 622). While locked, Workshop's panel shows only the lock reason,
  not S-20.25's "Turn this on from Settings opened from the tray." (it
  returns when the lock goes).
- Real bugs found by review and fixed: a read key could revert staged
  changes with `?dry_run=true` (18.3); the last-used save could stall every
  named-key request on a slow disk (18.3) and raced a test's folder removal
  (KNOWN-PROBLEMS.md); cloudflared error lines could be taken for the
  address (18.6); keyless 404/405/OPTIONS through the public address (18.6).
- Spec questions added: rows 61 (needs_secret on keyless local connections;
  the owner: don't mark them, decision 620) and 62 (key-first on the public
  address, no preflight there).

## Next

1. Sprint 18 is complete; nothing of it is left but S-20.14 (item 5).
2. **Sprint 19 starts with 19.1, the wrong-key slow-down** through the public
   address (the owner's rule, decisions 620 and 621): its full plan is the
   last section of PLAN-27.md (CF-Connecting-IP, IPv6 grouped by /64, 5
   failures in 10 minutes, 429 with Retry-After, doubling lock up to 60
   minutes, table bounded at 10,000). When it is built, remove the lock of
   18.8 (crates/gateway/src/tunnel/locked.rs) in the same milestone. The
   helper's untested drafts may still be in the night's scratchpad
   (`C:\Users\CLEANR~1\AppData\Local\Temp\claude\c1cf0170b4415f4d\edeecd83-0001-4890-bf41-e1d03afa85a7\scratchpad`,
   tries.rs and others); the plan section is the source of truth.
3. **19.2: the llama.cpp download tightened like cloudflared's** (decision
   620): `RUNVIL_GITHUB_API_URL` honoured only on this computer, downloads
   only over https from GitHub hosts, redirects limited (see 18.6's
   `tunnel/download.rs`).
4. Then sprint 19 as ROADMAP-ORDER.md lists it (12, 14, the web search
   leftovers 7e: S-23.9's age and site name, and `extra_snippets=true`).
5. S-20.14 (Remote's "＋ Add API key" opening Secrets) is left from 18.9.

## How the conductor works (keep doing this)

- Helper rules and the push script: copy `helper-rules.md` and `push.sh`
  from the shared notes folder
  `C:\Users\cleanroom\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_8bbc303f-167f-4c1d-9d5a-28af70de52e8\`
  into the new scratchpad, change "sprint 18"/"18.N" in the rules to the new
  sprint, and add sprint 18's two rules (already in this night's copy): after
  any web/src change, `npm run build` in web and `cargo xtask web-check`
  last; run the whole of each related conformance file, not a narrow filter.
- push.sh runs the pre-push hook (every check in CLAUDE.md), the release
  clippy, `git push origin main` and the release build. Run it in the
  background to a log; read its `===`, `Summary [`, `passed (`, `FAIL [`,
  `all checks` and `->` lines. It reports exit 0 even when the push fails:
  check for the `->` line. Builders must run `cargo doc` with -D warnings
  after their LAST fix (a doc link stopped one push tonight).
- One builder at a time; a fresh reviewer (sonnet) per milestone; fixes go
  back to the builder; key or security fixes are re-checked by the same
  reviewer. While a push runs, the next builder only reads and plans.
- The conductor runs the browser tests each builder names (`node test.ts
  --owner-approved tests/<file>.spec.ts ...` in `web/`, one Chrome, alarm
  on). Rebuild the demo (`node sketches/demo/build.ts`) with every screen
  change (decision 621).
- Before each milestone check weekly usage; stop safely at 95%. Hand over at
  80% of context.
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd, the release
  exe, or the swap-installer program outside its tests.

## The owner's answers this night

620. Sketch OK; don't mark local/home-network connections "Needs an API
     key"; tighten the llama.cpp download in sprint 19; the wrong-key
     slow-down before the public address can be turned on.
621. Lock the public address now; Secrets then Security tonight; the demo
     rebuilt with each screen; the slow-down is sprint 19's first milestone;
     all pushed before 8 AM; no sprint 19 work tonight.
622. The Settings item planned as "Gateway" is named "General" (sprint 20
     builds it; SPEC-QUESTIONS row 63). The agent tools' switch
     (`server.mcp_server`, feature 39) goes in General, not a tab of its
     own, unless it grows more settings (decided with its sketch).

Nothing waiting for the owner.

Open for the spec side (no answer needed): SPEC-QUESTIONS rows 57 to 63.

