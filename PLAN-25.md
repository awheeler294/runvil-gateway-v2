# Plan for feature 25: Hugging Face token, gated and private models

Sprint 14, milestones 14.7 to 14.11 (accepted by the conductor,
2026-11-23). Behind the scenes only: no page changes (the token's row
comes with Secrets, feature 35; the "Gated" and "Private" badges with 36;
`sketches/MISSING-FROM-MOCK.md`).

## In short (for the owner)

The Gateway gets a route to save, replace and clear your Hugging Face
token. Like any setting, the change is staged first, then applied. The
token is saved encrypted and only ever shown as `***`. It also gets a
check that Hugging Face accepts a token, a relay for browsing a mirror or
gated repos, and a fallback: when Hugging Face refuses a token that has
expired, public models still download, without it.

## Already built (no work)

S-17.4 and S-17.5 for search, model pages, versions and downloads. S-3.8
for the download routes and the load route's cookie/key rule. The staging
engine's 422 `set_by_environment` refusal. `[hf] token` saved encrypted
(feature 26).

## The parts, in build order

### 25a (milestone 14.7): the token route, and the token live after apply
- `GET`, `PUT`, `DELETE /admin/hf/token` (S-17.8), staged through 37a's
  shared staging write: revision (E-1.1, E-1.2), dry run (E-1.4),
  refusals pointing into the body (E-1.5), who staged it (E-1.15) and the
  change log (E-1.19). `GET` reads the `hf.token` entry (status, hint,
  source; `source: null` when there is none) plus the saved key's own
  status (S-2.12, S-2.14), with the revision.
- The Gateway's own token becomes one shared value that can be swapped
  while running. The Hugging Face routes, the download routes and the
  loads all read it. It is recomputed at apply (the file, then
  `HF_TOKEN`, then the saved token) and hidden from the log. `hf.token`
  no longer waits for the next start (S-2.25: "next request").
- IDs: S-17.8, S-2.25, S-2.12 (route part), S-2.13 (this key).

### 25b (milestone 14.8): the token check
- `POST /admin/hf/token/validate` (S-17.9), with its memory and limits
  (S-17.10). Includes a test from runvil-gateway#25 (a made-up token is
  `invalid`). File: `hf/validate.rs`.

### 25c (milestone 14.9): the relay
- `GET` and `HEAD /admin/hf/relay/{tag}/{path}` (S-17.11, S-17.12,
  S-17.15), with S-4.15's tag (HMAC, random key per start), tested inside
  the code. `/health` stays exactly `{"status":"ok"}` (DECISIONS.md
  D-107). File: `hf/relay.rs`.

### 25d (milestone 14.10): a refused token read again without it
- S-17.6, S-17.7 and S-18.14 in file lists, downloads (load and download
  routes) and the version list, plus the load's notice and
  `hf_token_rejected`. Files: `download/hub.rs`, `fetch.rs`, `list.rs`,
  `hf/versions.rs`.

### 25e (milestone 14.11): the load route's own token header
- S-10.30, the load part of S-18.13, and S-18.4's advice text.

## Left for later (not-yet-built lines kept)
- S-17.30 and `/health`'s `hf_relay`: feature 14 builds `/health`'s full
  body (D-107 wins).
- S-17.34: in this build, a load with a copy on the computer never asks
  Hugging Face, so the notice has nothing to say yet.
- S-9.18 waits for feature 10, S-10.25 for 11 and S-18.31 for 23.

## Decisions (accepted by the conductor)
- `GET /admin/hf/token` gives `source: null` when there is no token.
- S-17.34 stays not built (see above).

## Done: 25a (milestone 14.7)

**What the Gateway now does.** `GET /admin/hf/token` says whether a
Hugging Face token is in use, where it comes from (`file`, `environment`,
`stored` or null), the saved token's own status and the revision (with
`ETag`), never the token itself. `PUT` stages a new token (spaces and
quotes trimmed, 1 to 512 characters). `DELETE` stages its removal. Both
go through the same staging write as every settings route: the revision,
dry runs, every check, refusals pointing at `/token`, who staged it and
the change log. While `HF_TOKEN` decides, `PUT` is 422
`set_by_environment`. A `${NAME}` reference is refused, since references
are written only by hand. After the apply, the new token (encrypted in
the store, hidden from the log) is used from the next request to Hugging
Face by the Hugging Face routes, the download routes and the loads,
without a restart. `hf.token` now shows `applies: next_request`, and its
apply answers `reloaded`, not `restart_required`.

**Files.** New in the `hf` area: `hf/own_token.rs` (the shared token),
`hf/token.rs` and `hf/token/routes.rs` (the route, split so the routes
sit in a routes.rs), and tests and examples. Changed: `hf.rs`,
`llama/loads.rs`, `llama/loads/files.rs`, `startup.rs`,
`startup/services.rs`, `settings/live.rs`, `settings/apply/effects.rs`,
`settings/apply/routes.rs`, the docs and the page's generated types, and
`not-yet-built.txt` (S-17.8 and S-2.25 done; S-2.12, S-2.13 and S-2.14
narrowed). Conformance: new `tests/hf/token_route.rs`, plus the route
added to the cross-site lists.

**Left.** 25b to 25e as planned. The token's row on the page comes with
feature 35.

### Review fixes (14.7)
1. Start-up model downloads now read the token for each model, so a
   model still waiting its turn uses a token applied meanwhile
   (`download.rs`, `startup.rs`, `startup/services.rs`).
2. While `HF_TOKEN` decides, any `PUT /admin/hf/token`, even of `"***"`,
   is 422 `set_by_environment` and stages nothing, whether or not a token
   is saved. The check reads `gateway.toml` as it is on disk.
   `settings/stage/refusals` is now visible inside the crate for this.
3. The token in `PUT`'s body is marked `writeOnly` in the OpenAPI
   document, and the docs were regenerated.
4. New tests: a load and `POST /admin/downloads` use the applied token
   for the cookie (`tests/download/hf_token.rs`), and the order after an
   apply is file, then `HF_TOKEN`, then saved (`effects::own_hf_token`,
   inside, plus file then `HF_TOKEN` from outside).
