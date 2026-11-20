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

## 2026-11-19, sprint 4: the browser tests locked the Windows account

Not a test that failed once; an incident, recorded here by the owner's
order.

- **What happened:** Windows' security log shows 36 failed sign-ins
  (Event 4625) between 5:19 PM and 5:48 PM, made by
  `C:\Program Files\Google\Chrome\Application\chrome.exe` in the cleanroom
  account, and the account was locked out (Event 4740) at 5:21 PM and
  5:48 PM. The owner was not using Chrome in this account.
- **When the browser tests ran** (from sprint 4's session records): helpers
  ran Playwright at 3:48, 4:00, 4:05, 4:15, 4:36, 4:37, 4:43 and 4:57 PM,
  then at 5:20, 5:21, 5:22, 5:23, 5:31, 5:37, 5:49 and 5:52 PM; each push
  (4:18, 5:00 and 5:56 PM) ran them again through the pre-push hook. The
  5:19 to 5:48 PM failures fall on the helpers' runs during milestone 4.4.
  Not yet known: whether the earlier runs (3:48 to 5:00 PM) and the later
  ones (5:49 to 5:56 PM) also made failed sign-ins (the owner to check).
- **Cause (from reading, Chrome was not started):** at start-up, Chrome on
  Windows checks whether the Windows password is blank by trying to sign in
  with an empty password (`CheckBlankPasswordWithPrefs`, which calls
  `LogonUser` with `""`, in Chromium's
  `chrome/browser/password_manager/password_manager_util_win.cc`). Windows
  counts it as a wrong password (4625, logon type 2). Chrome keeps the
  answer in the profile's `Local State` file
  (`password_manager.os_password_blank` and
  `password_manager.os_password_last_changed`) and skips the check when
  the cached time is not older than the password's last change. Playwright
  starts Chrome with a brand-new temporary profile every time (and again
  after every failed test), so the answer is never kept and each start
  makes one failed sign-in. The same behaviour is reported publicly for
  Chrome 152 to 156 (vercel-labs/agent-browser issue 2232,
  ryanportfolio/Harness-Firmware pull request 274). The installed Chrome
  is 157.0.8103.79; 158.0.8127.36 is downloaded and waiting to install.
- **Not the cause:** the Chrome that has been open in this account since
  5:18 AM (started from the Start menu at sign-in) uses the account's
  normal profile, where the answer is kept. The Rust tests never open a
  browser (test builds of the Gateway write the address to a file instead).
- **Done so far:** the browser tests are switched off:
  `web/playwright.config.ts` refuses to run and the pre-push hook skips
  them. CLAUDE.md has the new rule (tests never cause a failed Windows
  sign-in). No Windows setting was changed.
- **Status:** open. A fix and a way to prove it are proposed to the owner;
  nothing is built until the owner answers.

### The fix's one approved run (2026-11-19, 6:36 PM)

- **Built:** each browser test starts its own Chrome on a new temporary
  profile whose `Local State` already holds the answer ("not blank",
  `os_password_last_changed` set to the largest 64-bit number); Playwright's
  own `browser` is refused; an alarm (`web/CHROME-ALARM.txt`) stops every
  later browser test if Chrome changes that answer
  (`web/tests/harness/chrome-profile.ts`).
- **Run (the owner's go, on Chrome 157.0.8103.79 because the owner kept
  Chrome open):** started 6:36:13 PM, ended 6:36:30 PM (Pacific). Chrome
  started once, for the first test (about 6:36:14 to 6:36:20 PM).
- **Result: the fix did not hold.** After that Chrome closed, its
  `Local State` held `os_password_last_changed` "13439613127365810", which
  is 5:52:07 PM today: the account's password-change time as Chrome reads
  it from Windows, plus Chrome's one second. Chrome writes that only after
  checking the password again, so this start probably made one failed
  sign-in. The alarm worked: it wrote `web/CHROME-ALARM.txt` at 6:36:21 PM
  and the other 27 Chrome tests refused to start Chrome (the one test that
  needs no browser passed). No test Chrome or test folder was left behind.
- **Why the far-future time did not work:** not known yet. Chrome 157 may
  treat a kept time later than now as invalid; its source for that version
  has not been read.
- **Status:** browser tests still off; `web/CHROME-ALARM.txt` stays until
  the owner says otherwise. Waiting for the owner.
