# Plan for sprint 18, security: feature 27 Security extras (item 7f), the scoped keys from 37, and the Secrets and Security screens (part of 35)

Draft by the plan helper, 2026-11-27; not yet accepted. Spec read at
gateway-spec `0441649`. Sources: ROADMAP-ORDER.md ("Today's sprints",
sprint 18; item 7f), ROADMAP-MENU.md 27, 35, 37; SPEC.md S-2.31, S-3.1,
S-3.12 to S-3.22, S-20.23 to S-20.25; ENHANCEMENTS.md E-1.15 to E-1.19,
E-2.2, E-3.5, E-3.6; not-yet-built.txt; the owner's mock (the gist); decisions
409 and 479; sketches/MISSING-FROM-MOCK.md.

## In short (for the owner)

The Gateway gets: security headers on every answer; a list of websites you
choose that may call it from a browser; a way for an app to check it is
talking to the real Gateway before sending its key; several named keys, one
per program, each with an expiry date and a power level ("read", "stage" or
"admin"), revocable one at a time; and, last, the optional public address
through Cloudflare (off unless you turn it on). On the page: Settings >
Secrets and Settings > Security. Your mock has a Secrets page (a rail item)
but not most of what the spec puts on it, and has no Security screen at all,
so **one sketch comes first**; the screens wait for your OK while everything
behind them is built. Nine milestones, 18.1 to 18.9. Five questions for you.

## Already there (no work)

- The route table (`crates/gateway/src/http/registry.rs`): each route names
  its `Access` kind; the gate (`http.rs` `checked`) runs Host check, route
  lookup, this-computer check, cross-site check (`http/trust.rs` `origin`,
  S-3.18 for the Gateway's own address only), then the key check
  (`http/key.rs`, constant time, the Gateway's key only). `Credential` (Key,
  Cookie, Nothing) reaches each handler.
- `[server] cors_origins` and `public_tunnel` are read and checked
  (`settings/keys/sections.rs`, `settings/values.rs`), with no effect yet.
- S-3.12 (no `Access-Control-*`, OPTIONS 405), S-3.13 (the page's own
  headers), S-3.14 and the key masking of S-21 (`log/mask.rs`) are built.
- The change log (`settings/change_log`, E-1.19) and `staged_by` (E-1.15)
  know `page`, `gateway_key` and `file`; the safe writer (S-2.33) is shared.
- The secret routes (`GET /admin/secrets`, `PUT`/`DELETE
  /admin/secrets/{name}`, E-1.14), `GET /admin/env`, `/admin/hf/token`,
  `/admin/endpoints*` exist: the Secrets screen needs **no new route**.
- Try it (`web/src/services/try-it.ts`) already refuses routes whose input
  is a key. Settings sections sign themselves up (`registerPart`, slot
  `settings`; `web/src/screens/settings/register.ts`).
- Libraries already in use: `sha2`, `hmac`, `rand`, `subtle`. **No new
  library.** `cloudflared` is a program the Gateway downloads (Apache-2.0,
  to be recorded in the proposal of 18.6, R-10).

## Rules for every milestone

- **Every new route:** S-3.18 runs before it (the gate does it; each new
  route gets a cross-site outside test anyway); its JSON body is read through
  `http/body.rs` (size limit, 60 s read limit); it calls no other server.
  Only 18.6 calls out (the `cloudflared` download, with the same connect and
  stall limits as the llama.cpp download, and a 30 s limit for the tunnel to
  report its address).
- **Key safety, checked by tests in each milestone that touches keys:** a
  named key is shown in full only in the create answer; never in
  `gateway.log`, model server logs, any error message, the request monitor,
  the log export ZIP, `GET /admin/config`, the change log, an export, the
  OpenAPI examples or Try it. `api-keys.toml` holds only the SHA-256 hash.
- Tests first and seen failing; names start with the spec ID; inside tests
  plus outside tests in `crates/gateway-conformance/tests/security/` (new
  files named below); `api-keys.toml` and `cloudflared/` added to the test
  safeguard (`safeguard.rs`) so a test touching the real ones fails.
- Merging for pushes (about 20 minutes each): 18.1+18.2 and 18.3+18.4 may
  share a push; 18.5 and 18.6 may not (18.6 waits for question 3).

## Milestones

### 18.1 (feature 27): security headers and chosen websites
- **What:** every answer (routes, refusals, bare 403s, 404/405, streams,
  the page) gets the four S-3.20 headers, added once in `http.rs`
  `dispatch` without doubling the page's own. The allow-list: a listed
  `Origin` passes S-3.18, gets `Access-Control-Allow-Origin` and `Vary:
  Origin`; an `OPTIONS` preflight from it answers 204 with S-3.19's headers;
  others keep 405. Keyless trust and the cookie never apply to a listed
  site. The S-3.18 refusal now names `server.cors_origins` (D-124 ends).
  The list takes effect at apply (held like `request_limit`).
- **Files:** `http.rs`, `http/trust.rs`, `http/gate.rs`, the apply path in
  `settings/apply*` (reload the list). Split `http.rs` if it passes 500.
- **Tests:** inside `http-origin-tests.rs` (listed, unlisted, `null`,
  empty, cookie from listed site refused, keyless from listed site refused);
  outside `security/headers.rs` (one sample of every kind of answer) and
  `security/allow_list.rs` (stage, apply, preflight 204, ACAO, a route for
  this computer still refuses another computer).
- **Lines removed:** S-3.20, S-3.19. S-3.18 shortened to "the public address
  (S-3.21)". S-2.31 shortened to `public_tunnel`.

### 18.2 (feature 27): named keys and the identity proof
- **What:** `POST/GET /admin/api-keys`, `DELETE /admin/api-keys/{id}`
  exactly as S-3.16 (this computer only, key or cookie; list problems,
  E-1.5); keys `rvgw-` + 48 hex from `rand`; `<home>/.runvil/api-keys.toml`
  through the safe writer; the key check compares the SHA-256 of a
  presented key with every stored hash in constant time; expired: 401 "This
  API key has expired."; revoked: the wrong-key 401. `POST /admin/identity`
  (S-3.17): HMAC-SHA256 of the challenge with the Gateway's key, `pid`,
  `version`; keyless on S-3.2's conditions, this computer only.
  The `rvgw-` shape joins the masking of S-21.13 (proposed decision 2).
- **Files:** new `auth/named_keys.rs` (+ `-tests.rs`, routes in
  `auth/routes.rs` or `auth/named_keys/routes.rs`), `auth/identity.rs`,
  `http/key.rs`, `http.rs` (a `Credential` for a named key),
  `log/mask.rs`, `log/monitor*` (shape masking), `safeguard.rs`.
- **Tests:** inside: hash only in the file, constant-time compare,
  expiry, revoke takes effect at once, write failure 500
  `config_write_error` changes nothing, HMAC known vector; outside
  `security/named_keys.rs` (create, use as Bearer and `x-api-key`, list
  shows no key, revoke, expired, 404 `api_key_not_found`, 400s, 403 from
  another computer, the key absent from `gateway.log`, `GET /admin/config`
  and the log export) and `security/identity.rs` (proof checks, keyless,
  400s); `http-keyless-tests.rs` gains `/admin/identity`.
- **Lines removed:** S-3.16, S-3.1, S-3.17, S-2.33; S-3.15 if the builder
  confirms the cookie and `/auth?key=` parts are done (else shortened).
  S-3.2 and S-3.4 lose `/admin/identity` and the named-key routes.

### 18.3 (feature 37, scoped keys): scopes and the gate
- **What:** `scope` on create (`read`, `stage`, `admin`; none = `admin`),
  in the create answer and list rows; `last_used_at` per key (proposed
  decision 4). Each `Route` gains its least scope; the gate refuses before
  the route runs with 403 `api_key_scope_refused` and E-1.18's message; a
  `?dry_run=true` staging write counts as `read`. The Gateway's key and the
  cookie are `admin`. Only `admin` may use the named-key routes and apply
  (E-1.16). No key of any scope reaches `/admin/logs*`, `/admin/requests*`
  (already cookie-only). OpenAPI gets `x-scope` from the same field (E-2.2;
  run `cargo xtask docs`, web typecheck).
- **Files:** `http/registry.rs` (+ `operation.rs`), every `routes.rs` (one
  field each), `http.rs`, `auth/named_keys.rs`, `docs/openapi.json`.
- **Tests:** inside `registry-tests.rs`: every route's scope matches the
  E-1.18 table (all GET/HEAD `read` but the named-key and log routes; the
  listed POST checks `read`; staging writes `stage`; the rest `admin`);
  outside `security/scopes.rs` (a read key: GET yes, stage no, apply no;
  a stage key: stage yes, apply no, create key no; dry run with a read key).
- **Lines removed:** E-1.17, E-1.18, E-2.2. E-1.16 shortened to E-3.6.

### 18.4 (features 37 and 27): what a stage key may stage, and the change log
- **What:** a `stage` key's write holding new key text is refused (E-3.5);
  `POST /admin/endpoints/{id}` from a `stage` key stages the connection with
  its key `missing` and the review marks `needs_secret` (S-16.27, E-1.15);
  a `stage` key may revert only when every staged change is its own
  (E-3.6, proposed decision 5); `staged_by` and the change log show
  `named_key` with its name; `api_key_create`/`api_key_revoke` entries with
  id, name, scope; `GET /admin/config-log` open to `read` (E-1.19).
- **Files:** `settings/stage/review/by.rs`, `settings/change_log*`,
  `settings/resources/endpoints*`, `settings/resources/secrets*`,
  `settings/apply*` (revert), `auth/named_keys.rs`.
- **Tests:** inside per rule; outside in the existing `config` and
  `online` files plus `security/scopes.rs` (a stage key cannot send a key
  through any of `PUT /admin/config`, the section routes, the secret routes,
  endpoints; the log never holds a key).
- **Lines removed:** S-16.27, E-1.16. Shortened (the agent-tool parts stay
  for feature 39): E-1.5, E-1.6, E-1.15, E-1.19, E-3.5, E-3.6.

### 18.5 (feature 27): the public address, its listener (stand-in only)
- **What:** a third listener kind, `Public`, on its own loopback port: always
  the key, never keyless trust, never the cookie, this-computer routes 403,
  only the public name in `Host` (S-3.22, S-3.4, S-3.5); its origin passes
  S-3.18 while running. The tunnel runs a program found at a path given by
  the tests (the stand-in `fake-cloudflared` in `gateway-fakes`), reads its
  address, reports `state`/`address`/`error` in `GET /admin/config`
  (S-2.6); turning it on without the cookie: 403 `sign_in_required`;
  stops at apply-off and at shutdown (S-1.24). **Needs question 4 first**
  (where its code lives).
- **Tests:** inside listener tests; outside `security/public_address.rs`
  with the stand-in only (never a real tunnel, REQUIREMENTS.md).
- **Lines removed:** S-3.22, S-3.18; S-3.4/S-3.5/S-2.6/S-2.31 shortened.

### 18.6 (feature 27): downloading `cloudflared`
- **What:** the first turn-on downloads Cloudflare's official release into
  `<home>/.runvil/cloudflared/`, checked against its published checksum,
  then 18.5's runner uses it; failures give 500 `apply_reload_failed` and
  write nothing. Tested with `fake-github` only. **Waits for question 3.**
- **Lines removed:** S-3.21.

### 18.7 (features 27 and 35): the page's parts behind the scenes
- **What:** `web/src/services/secrets.ts` (rows from `/admin/endpoints`,
  `/admin/hf/token`, `/admin/config`, `/admin/env`, as S-20.23 lists, and
  the save calls) and `web/src/services/security.ts` (the allow-list and
  public address data), unit tests only; no screen. Try it: `POST
  /admin/api-keys` gets "No Try it here: its answer holds a new key, and
  keys are never shown on this page." (`try-it.ts` fixed list).
- **Tests:** `*.test.ts` (node), `try-it-guard.test.ts` extended;
  `npm run build`, `cargo xtask web-check`.

### 18.8 (feature 35): Settings > Secrets (after your OK on the sketch)
- Built from the approved sketch: S-20.23 exactly; the box is a hidden-text
  field cleared when the answer comes; saving stages (the bar).
- **Tests:** browser `tests/secrets.spec.ts` (the typed key is not in the
  page, storage, the request monitor or `gateway.log` afterwards; panel
  mode; HF_TOKEN lines). **Lines removed:** S-20.23; S-20.29 shortened.

### 18.9 (feature 27/35): Settings > Security (after your OK on the sketch)
- What question 1 settles; browser `tests/security.spec.ts`. No spec ID of
  its own (S-20.25's public-address part, if moved here).

## The sketch needed first: `sketches/settings-secrets-security.html`

Not in your mock (it has the Secrets rows, their chips and the "＋ Add key" /
"Replace" buttons, as a rail item). One clickable page, mock style, showing:
- **Secrets** as a section under Settings (not a rail item), with the new
  note "API keys for online providers and services. The Gateway keeps them
  encrypted and never shows them again."
- The hidden-text box that "＋ Add key" and "Replace" open, with Save
  (staged into the "changes not applied" bar) and a refusal message.
- What "＋ Add a key" offers (the rows without a key).
- The Hugging Face token row and the web search key row beside the
  connections; the "Enter again" chip.
- "From the environment variable <NAME>"; "Set by the environment variable
  HF_TOKEN"; "A saved token is kept but not used while HF_TOKEN is set" with
  Remove.
- The read-only `.env` list below: name, set or not, hint, settings using it.
- **Security** (nothing in the mock): "Allowed websites" (the list, add by
  typing an origin, the bad-origin message, remove, staged); "Public
  address" (the switch, state off/starting/running/failed, the address with
  Copy, the error, a plain warning, and in Workshop's panel "Turn this on
  from Settings opened from the tray."); and, only if you say yes to
  question 2, "Named keys" (rows: name, hint, scope, created, expires,
  expired mark, last used, Revoke asking first; "＋ New key": name, scope,
  expiry, then the key shown once with Copy and "You won't see it again").

## Proposed decisions (each easy to change later)

1. Security headers are added in one place for every answer; the page's
   own stricter headers (S-3.13) stay as they are, never doubled.
2. Named keys (`rvgw-` + 48 hex) are hidden by their shape in the logs,
   the export and the request monitor, since the Gateway keeps only their
   hash and cannot hide them by value (S-3.15 needs it).
3. A named key's id is 16 random hex digits; names may repeat.
4. `last_used_at` is kept in `api-keys.toml`, written at most once a minute
   per key; a failed write only logs a warning.
5. E-3.6 (a stage key reverts only its own changes) is built now with
   stage keys, not with feature 39, so a stage key can never drop your
   staged changes; only its agent tool waits for 39.
6. The identity route is open to every scope (it changes nothing and
   keyless callers may use it).
7. Try it never runs "create a named key" (its answer holds a key).
8. Capabilities (E-1.20) stays with sprint 20 ("the last pieces of 37").

## Questions for you (recommendation first)

**Answered (the owner, 2026-11-27, evening): yes to all five
recommendations**, recorded as decisions 615 to 619 in order: 615
Security holds the allowed websites and the public address; 616 a
named-keys screen now, on Security; 617 the builder may read Cloudflare's
public `cloudflared` release page and quick-tunnel docs, only for the file
names, the checksum and the address line (CLAUDE.md's reading list); 618 a
new code area `tunnel`; 619 the identity proof is keyless from this
computer always (SPEC-QUESTIONS.md row 60). 18.5 and 18.6 no longer wait.

1. **What goes on Settings > Security?** Recommend: allowed websites and the
   public address (moved here from Settings > Gateway, where S-20.25 puts
   it); trust and home-network settings stay in Gateway.
2. **A screen for named keys now?** You put it on the later list (decision
   409) before adding Security (479). Recommend: yes, on Security, since
   without it keys can be made only by a program.
3. **May the builder read Cloudflare's public `cloudflared` release page and
   its quick-tunnel docs** (only for the file names, the checksum and the
   line that reports the address)? Not on the allowed list. Recommend yes;
   until then 18.6 is not built.
4. **A new code area `tunnel`** for the public address (download and
   running `cloudflared`), beside `llama`? Recommend yes (CLAUDE.md asks
   for your OK on a new top-level area).
5. **The identity proof when "trust programs on this computer" is off:**
   S-3.2 lets it in keyless only with trust on, S-3.17 says it never needs a
   key. Recommend: keyless always from this computer (S-3.17's intent), and
   a line in SPEC-QUESTIONS.md.

## Later list (not built)

- A limit on how many named keys there may be; renaming a key.
- Capabilities `GET /admin/capabilities` (E-1.20): sprint 20.
- Agent tools' parts of E-1.19, E-3.5, E-3.6 (`via: mcp`, `discard_changes`):
  feature 39.
- Showing each route's scope on the API page (beyond `x-scope` in the file).

## Conductor's notes (2026-11-27, end of the day)

- 18.1 was planned in detail by its builder but not started (not enough
  time left for a build, review and push before 6:30 PM). Its plan, for the
  next builder: `[server] cors_origins` read into the settings and held in
  the Gate, replaced at apply like `request_limit`; a listed Origin passes
  S-3.18, never gets keyless trust or the cookie; an `OPTIONS` from a listed
  site to a served path answers 204 with S-3.19's headers (a this-computer
  route still gives another computer its bare 403); the four S-3.20
  headers added in `respond` only where missing; route-set
  Access-Control-* headers removed; a listed site gets its own origin back
  in Access-Control-Allow-Origin plus `Vary: Origin`; the S-3.18 refusal
  names `server.cors_origins` (about 10 test files and the README
  updated). Workshop's proxy passes only status, Content-Type and body
  (C-8.4), so nothing there breaks.
- Proposed by that builder, for the conductor to decide: a listed origin
  matches as written, letter case ignored, a default port not treated as no
  port; any `OPTIONS` from a listed site counts as a preflight.
- The owner's questions 1 to 5 above are answered (decisions 615 to 619).
