# Plan 24.20: Settings > Gateway and the Stop button (feature 35, S-20.25's Gateway part, S-20.28)

From the owner's approved sketch `sketches/stop-button.html` (2026-12-03, as recommended): tab "Gateway"
(second, after System), Stop in its own box at the bottom, an in-page "Stop the Gateway?" question,
a red notice on a refusal, the box absent in Workshop's panel.

## Done: 24.20
- `POST /shutdown` accepts the page's cookie (route access ThisComputerKeyOrCookie), so no Rust change.
- `core/api.ts`: one narrow `stopGateway()` (browser only, exactly `POST /shutdown`); `send()` and Try it still refuse it; after a 2xx the page asks for nothing more.
- `parts/gateway/` (read, words, controller, draw, register, css): the plain settings of [server], [timeouts], [local], [downloads], [hf], [ui] (changeable ones are boxes staged through the existing stager; others read only with the reason), then the Stop box.
- Left out: settings that carry a report (cache place, home-network, public address, scan folders), secrets, list values (their own screens); friendly names (rows show the key); the rail going grey after a stop (the side list hides).
- Browser tests written, not run: `web/tests/gateway-stop.spec.ts`; section lists updated in `caches.spec.ts`, `llama-cpp.spec.ts`, `secrets.spec.ts`.
- not-yet-built.txt: S-20.28 and S-1.26 removed; S-20.2 and S-20.25 reworded.
