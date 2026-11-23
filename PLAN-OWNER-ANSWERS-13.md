# Plan: the owner's answers to sprint 13's list (milestones 14.1, 14.2)

Written 2026-11-23 (sprint 14) by the conductor. Decisions 397 and 398 in
OVERNIGHT-DECISIONS.md (read 368, 369, 377, 378, 379 too).

## 14.1 (feature 26): keys in headers and env show as "***" (decision 397)

- `GET /admin/config` shows every value of `[[endpoint]] headers` and every
  value of a `[[local_model]]` `env` as `"***"`, the same as other keys
  (decision 368's rules: an empty value shows `""`; a value that is a single
  `${NAME}` shows the reference as written). Names (header names, env
  variable names) stay visible.
- Same anywhere else the settings are shown as text or values: the
  settings view (`settings`), the pending review rows and change set, dry
  runs, refusal messages and `error.errors`, the change log when it comes.
- Round trip: sending `"***"` back for a header or env value keeps the
  value already there, under the same rule as other keys (decision 377: a
  header's value is kept only for the endpoint at the same address; an env
  value only for the same model entry). A literal `"***"` is never written.
  `env` still may not be changed by a staged write (13.3); sending it back
  as `"***"` counts as unchanged.
- Tests: an outside test with a marker value in a header and an env value,
  proving no route shows it; round trip keeps both.

## 14.2 (feature 26): `${NAME}` keys only by hand edit (decision 398)

- A staged write (`PUT /admin/config`, its dry run, and every later
  settings route) is refused (422, one problem per place, with a hint) if
  it puts a `${NAME}` reference into a key field (an endpoint's `api_key`, a
  header value, the web-search key, the Hugging Face token, or any other key
  field) where the current file (staged, else applied) doesn't already have
  that same reference for the same item at the same address.
- Kept: a reference already in the file, sent back unchanged for the same
  item at the same address (a round trip). A changed address with the
  reference still in it is refused (the reference would follow to a new
  place).
- Hand edits of `gateway.toml` keep working as before.
- Settings that are not keys (for example paths) are not affected.

## Done: 14.1 (milestone 14.1)

What the Gateway now does (feature 26, decision 397):
- `GET /admin/config` shows each value of `[[endpoint]] headers` and of a
  model's `env` as `"***"` (blank as `""`, a lone `${NAME}` as written);
  header and variable names stay. So do the `settings` entry
  `local_model.<name>.env`, the staged config in `GET /admin/config-pending`,
  the review's rows and a dry run's rows (each value `"***"` or null; a
  changed header still gets its row), and refusals (names only).
- Sent back, a header's `"***"` keeps the current value (staged, else on
  disk) for the same connection at the same address; at a new address the
  header is dropped (no problem, as with `api_key`); with nothing to keep it
  is a 422 problem (`endpoint.<id>.headers.<Name>: there is no saved value
  to keep`). An `env` value's `"***"` keeps the value on disk for the same
  model, so it counts as unchanged. A literal `"***"` in a header or `env`
  value is never written (refused).
- TOML error messages also hide header and `env` values (S-3.15).

Files: `settings/view/config.rs`, `view/report.rs`, `stage.rs` (+3 lines),
new `stage/hidden_values.rs`, `stage/checks.rs`, `stage/document.rs`,
`stage/review.rs`, `stage/review/rows.rs`, `stage/secrets.rs` (two helpers
shared), `settings/hide.rs`; tests beside them and in
`gateway-conformance/tests/config/hidden_values.rs` (new) and `view.rs`.

Left: the log does not yet hide header or `env` values by their text
(only keys); the change log is not built yet. 14.2 not started.

### Review fixes (14.1)

- Finding 1 (S-2.8): a review or dry-run row for a whole `headers` or
  `env` table (`endpoint.<id>.headers`, `local_model.<name>.env`) now says
  `"secret": true`, like other key rows; its values stay `"***"` or null
  with the names shown. Inside test `s2_8_header_and_env_rows_...` (seen
  failing first) and the outside `hidden_values` test check it.
- Findings 2 and 3: no change (for the owner). Proposed decisions 1-3
  accepted by the conductor.
