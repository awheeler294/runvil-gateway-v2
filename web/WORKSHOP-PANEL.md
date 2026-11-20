# How Workshop's Gateway panel frames the page

Read on 2026-11-19 from Workshop's public code, `cppalliance/runvil-workshop`
at commit `956e780085c90f25fada39afd7f96c65e76bf8a7` (2026-11-18), in a
temporary copy deleted afterwards (milestone 4.2, step 1). Facts only; the
paths are in that repository.

## The page is served from Workshop's own address

- `crates/workshop/server/src/routes/gateway_config.rs` proxies the page:
  `GET /gateway/config/` fetches the Gateway's `/config/`, and
  `GET /gateway/config/{*path}` fetches `/config/{path}` (paths with `.`,
  `..` or a backslash are refused). The iframe is therefore same-origin with
  Workshop, not with the Gateway (to avoid console windows flashing on
  Windows). This is why the page must load its files by relative paths
  (C-8.1).
- The fetch goes through `crates/workshop/gateway/src/client.rs`
  `forward`, which attaches the bearer key and follows the HTTP client's
  defaults.
- `relay` in `gateway_config.rs` copies back only the status, the
  `Content-Type` and the body, and adds `Cache-Control: no-cache` for the
  page's files. **No other header of the Gateway's reaches the browser**:
  not its Content-Security-Policy, not `X-Frame-Options`, not `nosniff`.

## Framing headers: Workshop's own policy

- `crates/workshop/server/src/csp.rs` stamps a Content-Security-Policy on
  every Workshop response. For paths starting `/gateway/config/` it uses
  `POLICY_FRAMEABLE`:
  `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
  connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:*
  ws://localhost:* ws://[::1]:*; img-src 'self' data: blob: https:;
  worker-src 'self'; object-src 'none'; base-uri 'none';
  frame-ancestors 'self'`. Workshop sends no `X-Frame-Options`.
- So the Gateway's `frame-ancestors 'none'` and `X-Frame-Options: DENY`
  (S-3.13) do not block the panel. This matches S-3.13 ("Workshop's own
  policy in place of these headers"). The page must still have no inline
  script (`script-src 'self'`).

## The iframe

- `crates/workshop/ui/src/parts/gateway/gateway-config-panel.ts`: the
  iframe's `src` is
  `/gateway/config/?mode=panel&bridge=<encodeURIComponent(workshop origin)>`
  with no hash, `title="Gateway Config"`, and
  `sandbox="allow-scripts allow-same-origin"` (no forms, popups, downloads
  or top navigation).

## The key

- The page never holds a key. Workshop's server attaches it: page files
  through `/gateway/config/...`, API calls through
  `/gateway/api/{*path}` (`gateway_forward`). That proxy forwards any
  method under `/admin/` except `GET /admin/progress`, plus `GET /v1/cache`
  and `DELETE /v1/cache/<64 hex>`; it refuses dot segments and backslashes.
  It adds `Content-Type: application/json` when there is a body.
- `GET /gateway/origin` answers `{"origin": "<gateway base URL>"}`.

## The message bridge

- Workshop side: `crates/workshop/ui/src/parts/gateway/gateway-config-bridge.ts`
  and `crates/workshop/ui/src/services/gateway-config-api.ts`; its test is
  `crates/workshop/ui/test/gateway-config-bridge.mjs`.
- A window-level `message` listener accepts a message only when
  `event.origin` equals Workshop's own origin (the Gateway's origin is
  refused), and replies to `event.source` with that exact origin as the
  target, never `"*"`.
- Page to Workshop:
  - `{type: "rv-bridge-ready"}`, answered with
    `{type: "rv-context", theme: "dark", route: "#/local"}`;
  - `{type: "rv-api", id, method, path, body}`: `id`, `method` and `path`
    must be strings (otherwise dropped, no answer); `body` a string or
    null. A `path` not starting with `/` is answered
    `{status: 403, contentType: null, body: ""}` without a request.
    Otherwise Workshop calls `/gateway/api<path>` (POST, PUT and PATCH get
    `Content-Type: application/json`) and answers
    `{type: "rv-api-result", id, status, contentType, body}`
    (`body` as text, `contentType` or null; `status` 0 when Workshop's
    server could not be reached);
  - `{type: "rv-action", action}` with `apply`, `revert` or
    `download-started`: shown on Workshop's status bar, never answered.
- Unknown message kinds are dropped.

## When the panel is hidden

Read on 2026-11-19 at the same commit (milestone 4.4, in a temporary copy
deleted afterwards).

- The panel is a dockview panel (`GatewayConfigPanel` extends
  `crates/workshop/platform/workshop-part.ts`), registered as the panel
  type `config` in `crates/workshop/ui/src/parts/gateway/gateway.contribution.ts`
  and added with `dock.addPanel` in `crates/workshop/ui/src/parts/layout/zones.ts`.
- `createDockview` in `crates/workshop/ui/src/main.ts` and `addPanel` set no
  `renderer`, so dockview's default (`onlyWhenVisible`, per dockview's
  documentation; dockview itself was not read) applies: a panel whose tab is
  not showing has its content taken out of the document, which unloads the
  iframe. Opening the tab again loads the page afresh. Workshop sends no
  message for it.
- So a hidden panel runs no page and makes no calls; the page's own
  "only while showing" check (`document.visibilityState`) covers a minimised
  or hidden Workshop window.

## The Runvil icon

- `crates/workshop/ui/icons/runvil-icon.png` (128 x 128 PNG, sha256
  `ad7342738629f6145b33c2b3289fa80046fdb0d55564c8ea3d5ac354add0f01d`) and
  `crates/workshop/ui/icons/runvil-icon@2x.png` (256 x 256 PNG, sha256
  `930654f1e5a6f6692b5db01f17b23526d40be9670153e316a6b4ad1564809312`).
- The repository's `LICENSE` is the Boost Software License 1.0 (BSL-1.0),
  copyright The C++ Alliance, Inc.

## What the browser tests' stand-in copies (R-72)

The stand-in Workshop page, on a second loopback port, does what the files
above do: it serves the page under `/gateway/config/` from the Gateway with
its own frameable policy, iframes
`/gateway/config/?mode=panel&bridge=<its origin>`, answers the bridge with
the same shapes and origin checks, and forwards `rv-api` calls to the
Gateway with the key through the same allow-list.
