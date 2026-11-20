# Known problems

Tests that failed once and then passed (CLAUDE.md: such a test is not just
rerun; it is recorded here with what it printed and what else was running).

## 2026-11-19, milestone 2.3

- **Test:** `gateway-conformance` `models`
  `s1_2_s1_7_s1_8_s1_10_s1_12_s6_21_s9_1_s9_2_s10_23_c5_1_c5_2_a_profile_model_starts_and_is_listed_once_ready`.
- **What it printed:** panicked at `tests/models.rs:268:49`, "called
  `Option::unwrap()` on a `None` value".
- **What else was running:** only the full fast suite itself (no real-model
  test, no other build).
- **Cause:** a fault in the test, not the Gateway. Its `wait_for_list` helper
  asked `/v1/models` twice, checked the first answer and returned the second,
  which could differ while the model was becoming ready.
- **Fixed:** the helper now uses one answer. The test then passed in three
  full runs in a row.

## 2026-11-19, milestone 4.2

- **Test:** `gateway-conformance` `download`
  `first_run::s1_2_s2_15_s18_6_a_deleted_settings_file_is_written_afresh_and_nothing_is_downloaded_again`.
- **What it printed:** panicked at `tests/download/first_run.rs:221:34`,
  "called `Result::unwrap()` on an `Err` value: Os { code: 5, kind:
  PermissionDenied, message: \"Access is denied.\" }" (the
  `fs::rename(&install, &aside)` that moves the test's llama.cpp folder
  aside).
- **What else was running:** only the full fast suite itself (no real-model
  test, no browser test, no other build). The owner's Workshop, Gateway
  and llama-server were running as usual, untouched. It passed in the run
  just before and in the run just after.
- **Cause:** a fault in the test, not the Gateway. On Windows a process
  that has just exited, or a virus scanner, can hold a folder's files for a
  moment, so renaming the folder right after the Gateway stopped can be
  refused. `TestHome`'s removal already retried for this reason; the test's
  two renames did not.
- **Fixed (test-first):** the harness has a shared `rename_folder` that
  retries for 10 seconds with the same retry loop as `TestHome`'s removal
  (its own test holds a file open, checks a plain rename is refused, and
  checks the retrying rename succeeds once the file is closed). Both renames
  in `tests/download/first_run.rs` use it.
