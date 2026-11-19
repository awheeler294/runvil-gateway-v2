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
