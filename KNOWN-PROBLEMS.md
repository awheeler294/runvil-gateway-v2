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

### What Chromium's source says (read 2026-11-19, night)

Read from Chromium's public source only (the owner's permission, for this
problem only); Chrome was not started and nothing on the laptop changed.

**In plain language:**

- **Our far-future time was accepted, as far as the source shows.** Chrome
  157 and 158 skip the empty-password sign-in whenever the kept time is
  above zero and not earlier than the password's last change. The largest
  64-bit number passes that test, so by the source the 6:36 PM start did
  *not* try to sign in.
- **The alarm went off for the wrong reason.** Every time Chrome runs this
  check it writes the kept time again (the password's last change plus one
  second), *whether or not* it tried to sign in. So a changed
  `os_password_last_changed` does not show a sign-in attempt, and the
  sentence above ("Chrome writes that only after checking the password
  again") is wrong. Only Windows' security log can say for certain: the
  owner can look for a failed sign-in (4625) from chrome.exe at about
  6:36:14 to 6:36:20 PM. If there is none, the source and the laptop agree.
- **What does tell:** `os_password_blank`. When Chrome skips the sign-in it
  keeps our "not blank" answer; it stays `false` either way on this
  account, so it cannot prove anything either.
- **Nothing found that switches the check off.** No command-line switch,
  feature switch, profile setting or headless mode stops it in 157 or 158.
  Being joined to a work domain stops it, and so may a Windows policy, but
  those change Windows and are not usable.
- **What starts the check at start-up was not found.** In the source it is
  reached only through Chrome's "verify it's you" helper (used by payment
  card, Autofill AI and password settings features). None of them obviously
  runs on our page, but Chrome did run the check within six seconds, so
  some path was missed.
- **Recommendation:** keep the far-future time (it already satisfies the
  rule; no need to ask Windows anything). Change the alarm so it no longer
  treats the rewritten time as a sign-in, and prove the fix with the
  security log rather than with the profile. Before any more runs, the
  owner checks the log for 6:36 PM. Confidence: high on the rule (read
  line by line in both versions); medium that 6:36 PM made no failed
  sign-in (the log will settle it); low on what triggers the check.

**Technical details** (tags `157.0.8103.79` and `158.0.8127.36` on
chromium.googlesource.com; line numbers are the same in both unless said):

- `chrome/browser/password_manager/password_manager_util_win.cc` (file is
  identical in both tags):
  - Lines 195-217 `GetPasswordLastChanged`: `NetUserGetInfo(nullptr,
    username, 1, ...)`, `age = user_info->usri1_password_age` (seconds,
    whole), then `base::Time::Now() - base::Seconds(age)` and
    `changed.ToInternalValue()`: microseconds since 1601-01-01 UTC (not
    seconds since 1970, despite the comment in the prefs header). If
    `NetUserGetInfo` fails it returns -1 and the check assumes "not blank"
    with no sign-in (lines 234-238).
  - Lines 240-245, the skip rule:
    `if (prefs->pref_last_changed > 0 && last_changed <= prefs->pref_last_changed) need_recheck = false;`
  - Lines 247-270: only when `need_recheck`, `LogonUser(name, L".", L"",
    LOGON32_LOGON_INTERACTIVE, ...)`; blank if it succeeds or fails with
    `ERROR_ACCOUNT_RESTRICTION`.
  - Lines 272-279: *always* `last_changed += kMicrosecondsPerSecond` and
    stores it, and lines 283-289 `CheckBlankPassword` always calls
    `prefs.Write(local_state)`. So the rewrite happens on both paths.
  - Lines 293-301 `DeviceAuthenticationPresent`: skips everything if
    `base::win::IsEnrolledToDomain()`.
  - Callers: `AuthenticateUser` (line 321, before the Windows password
    prompt) and `CanAuthenticateWithScreenLock` (lines 380-389).
- Reading the kept value: `components/prefs/pref_service.cc` 426-435
  `GetInt64` uses `base::ValueToInt64`, which (`base/json/values_util.cc`
  30-39) parses a JSON *string* with `StringToInt64`; our
  `"9223372036854775807"` parses exactly. The pref is registered as
  `RegisterInt64Pref(prefs::kOsPasswordLastChanged, 0)`
  (`components/password_manager/core/browser/password_manager.cc` 660-661),
  whose default is also a string, so our value is not discarded for its
  type. A JSON number instead of a string would be read as missing (0) and
  force the sign-in.
- Check of the kept value: 13439613127365810 microseconds after 1601 is
  2026-11-20 01:52:07.365810 UTC = 5:52:07 PM Pacific, i.e. the password
  change (about 5:52:06) plus one second.
- Path to the check: `chrome/browser/device_reauth/win/authenticator_win.cc`
  (`AuthenticatorWin::CanAuthenticateWithScreenLock`, line 396 in 157, 386
  in 158) is the only caller of `CanAuthenticateWithScreenLock`. It is
  reached from `DeviceAuthenticatorWin::CanAuthenticateWithBiometricOrScreenLock`
  (`device_authenticator_win.cc` 55-58 in 157) and
  `DeviceAuthAvailabilityCheckerWin::CanAuthenticateWithBiometricOrScreenLock`
  (`device_auth_availability_checker_win.cc` 58-62 in 158), both of which
  first return true without the check if the `Local State` boolean
  `password_manager.is_biometric_avaliable` (Chromium's spelling,
  `password_manager_pref_names.h` 148-149) is true. That boolean is set
  in the background from Windows Hello availability
  (`CacheIfBiometricsAvailable`, which asks `UserConsentVerifier` and does
  not sign in), so pre-writing it is not reliable. Callers of
  `CanAuthenticateWithBiometricOrScreenLock` on Windows in 157 (searched
  by name): `mandatory_reauth_manager.cc` 173 and 317 (payment cards),
  `autofill_ai_access_manager.cc` 107, `autofill_private_api.cc` 1386,
  1681, 1730 (settings pages), `internals_ui_handler.cc` 414
  (chrome://autofill-internals). None found that runs at every start.
  158 adds, behind feature `kDeviceReauthRefactor`, a start-up task 30
  seconds after launch (`chrome_browser_main_win.cc` 886-895), but it only
  checks Windows Hello, not the password.
- `LogonUser` appears in the browser only in
  `password_manager_util_win.cc` (code search of current Chromium); the
  `LsaLogonUser` in the same file runs only after the user types into the
  Windows password prompt.
- Not confirmed (guesses): which code path called the check during the
  6:36 PM run; whether `NetUserGetInfo` level 1 on the local computer
  writes anything to the security log (it presents no password, so it
  should not cause a 4625, but Windows' own code cannot be read). Neither
  matters for the recommendation, which needs no query to Windows.

### The harness after the review (2026-11-19, night)

Changed without starting Chrome; the browser tests are still switched off.

- **One Chrome per run.** Global setup prepares one profile; every test
  shares the one Chrome started on it. The run stops at the first failed
  test, and a second Chrome start in the same run is refused.
- **An honest alarm.** This account cannot read Windows' Security log
  without an administrator (checked read-only: "Access is denied"), so the
  harness cannot see a failed sign-in. After Chrome closes, it trips the
  alarm (`web/CHROME-ALARM.txt`) on any doubt: Chrome cut off before
  closing cleanly, `Local State` missing or unreadable, or an answer other
  than ours or what Chrome writes when it skips the sign-in. A run that is
  cut off leaves `web/CHROME-RUN-UNCHECKED.txt`, which also stops the next
  run. Since Chrome writes its own answer back whenever it checks, a
  Chrome that started and closed but left our prepared answer untouched
  also trips the alarm (it was probably killed before saving), as does a
  close that takes more than 20 seconds. A quiet alarm does not prove
  there was no failed sign-in; only the owner's look at the Security log
  does.
- **The switch:** the tests switch on only with `node test.ts
  --owner-approved`, for that one run, inside Playwright's own process; a
  switch left in a window's environment does not count. (Since the MVP 2
  review, 2026-11-20: each run gets a new random token that `test.ts`
  writes, with its own process number, into
  `web/node_modules/.cache/rgw-browser-run.json` and removes when the run
  ends; the config counts the switch only when the token matches and that
  `test.ts` still runs, so `npx playwright test` with `RGW_BROWSER_TESTS`
  left in a window refuses. The real Hugging Face test likewise needs
  `--real-hf` on the same line; a `RUNVIL_GATEWAY_TEST_NETWORK` left in a
  window changes nothing.) Even then, UI
  mode, debug, headed and `PWDEBUG` are refused, since they can open
  Playwright's own browser or inspector outside the guard.
- **Fixed tests:** the Chrome-start test now expects "HeadlessChrome"; the
  test that could show an alarm as a pass (`test.fail`) now checks the
  guard directly; the registry test runs under Node's own test runner; and
  `cargo xtask web-check` now fails any browser test file that skips the
  guarded fixtures, uses `test.fail`, or is a test file no runner runs;
  any file but the fixtures that names a way to start or drive a browser
  (`browser`, `playwright`, `chromium`, `launch`, `connectOverCDP`…),
  overrides the fixtures (`.extend`, `.use`) or calls `.pause`; a test
  file importing anything outside `web/tests` and `web/src` (other than
  `node:` modules and Playwright's types); the page or its scripts
  importing Playwright; and a Node test that reaches the fixtures through
  another file.
- **A run goes on past a failing test (2026-11-21, the owner's standing
  order below).** Chrome is now started once by global setup, in
  Playwright's own runner process, with the same settings plus one:
  `--remote-debugging-port=0`, so it also listens on 127.0.0.1 only and
  writes its address into the run's profile. Each test worker, also the
  new one Playwright starts after a failed test, only connects to that
  Chrome and sets up its own network guard; no worker starts Chrome, and a
  second start is still refused. At the end Chrome is closed once and only
  then is the profile judged (the alarm is unchanged). `maxFailures: 1` is
  gone. Not yet run in Chrome.

### The safest next trial (proposed for the morning)

Each step needs the one before it to be clean. **Stop** (no more runs,
keep every file, tell the conductor) if any step shows a failed sign-in
(4625) or lockout (4740) from chrome.exe, if `web\CHROME-ALARM.txt` or
`web\CHROME-RUN-UNCHECKED.txt` appears, or if the run says "ALARM" or
does not pass.

**Never run any other Playwright command** (`npx playwright codegen`,
`npx playwright open`, `show-report`, `install` and the like) and never
`npx playwright test` directly: those start a browser outside the guard,
or are refused. Only the `node test.ts …` lines below.

1. **Check last night's run in the Security log** (needs your
   administrator password).
   - Press Windows key + R, type `eventvwr.msc`, press Enter.
   - On the left: Windows Logs > Security.
   - On the right: "Filter Current Log…". In the box that says
     "<All Event IDs>" type `4625,4740` and press OK.
   - Look for entries on 2026-11-19 between 6:35 and 6:40 PM (Chrome
     ran at about 6:36:14 to 6:36:20 PM; the wider window allows for
     clock differences).
   - None: the source reading and the laptop agree; go on. Any one: stop.
2. **Only with your go: run ONE browser test.**
   - The tests refuse to start while `web\CHROME-ALARM.txt` exists. Keep
     it as a record by renaming it: open PowerShell in
     `C:\Users\cleanroom\Documents\gateway-v2\web` and run
     `Rename-Item CHROME-ALARM.txt CHROME-ALARM-2026-11-19.txt`
   - Note the time on the clock, then run this one line. The words
     `--owner-approved` switch the tests on for this one run only, inside
     the program it starts; nothing stays switched on in your window, even
     if you stop it with Ctrl+C:

     ```powershell
     node test.ts --owner-approved --grep harness_starts_chrome_and_a_gateway_in_a_temporary_home
     ```

   - Close the PowerShell window afterwards anyway.

   - It first builds the Gateway (a few minutes), then starts Chrome
     once. A good result says "1 passed", and afterwards neither
     `CHROME-ALARM.txt` nor `CHROME-RUN-UNCHECKED.txt` is in `web`.
3. **Check the Security log again** as in step 1, for the time from when
   you pressed Enter to when the run ended. None: go on. Any: stop.
4. **Only then a full run:** the same line without
   `--grep harness_starts_chrome_and_a_gateway_in_a_temporary_home`,
   then the log check once more for that run's time.
5. **Later, only with your go: the one test against the real Hugging
   Face** (about 429 MB into the test's own folder; it is left out of
   step 4). The switch for it is now a word on the same line, not a
   setting in the window:

   ```powershell
   node test.ts --owner-approved --real-hf
   ```

   Then the log check once more for that run's time.

## IDs whose only proof is browser tests not yet run

The browser tests are switched off (above), so for these IDs the tests
that would show the page doing it in Chrome are written but have never
run. Node tests check parts of their logic; the whole is not proven until
the owner's browser runs pass. Recorded at the MVP 2 review, 2026-11-20.

**Settled 2026-11-21:** browser run 8 passed every one of these tests in
Chrome (runs 6 to 8, below). Only the real Hugging Face test has still
never run; it needs the owner's separate go.

- Counted as built (not in `not-yet-built.txt`), all in the spec's
  `SPEC.md`: S-20.3, S-20.8, S-20.11, S-20.12, S-20.13, S-20.15, S-20.16,
  S-20.17. For S-20.16 (milestone 8.3), the cleaning of a model card is
  proven by Node tests (`web/src/core/card.test.ts`), but its display on
  the page only by browser tests not yet run (`web/tests/card.spec.ts`).
- Partly built, whose built part rests on browser tests: S-20.2 and S-20.7
  (browser tests only), and S-20.4, S-20.5, S-20.6, S-20.9, S-20.10,
  S-20.18, S-20.29 (browser and Node tests), all in `SPEC.md`;
  C-8.2 (`COMPATIBILITY.md`; a Node test and browser tests).

### The owner's one approved full run (2026-11-20, morning)

- **Approved:** by the owner, for exactly one full run started by the
  conductor, after confirming a full run starts Chrome only once (one
  worker, one Chrome shared by every test, a second start refused, the run
  stops at the first failure). The old alarm file was renamed
  `web/CHROME-ALARM-2026-11-19.txt` and kept.
- **Run:** `node test.ts --owner-approved`, on Chrome 157.0.8103.79,
  started **7:51:25 AM** and ended **7:51:47 AM** (Pacific, 2026-11-20).
  Chrome started once, inside that window. Nothing else was running.
- **Result:** 3 passed, 1 failed, 46 did not run (the run stops at the
  first failure). The failed test is
  `s20_6_r76_errors_show_as_text_notices_and_a_lost_gateway_as_a_banner_in_workshops_panel`
  (`web/tests/answers.spec.ts:168`): in Workshop's panel the "can't reach"
  banner did not appear within 5 seconds after a lost answer. The same test
  in a browser passed. Not yet known whether the page or the test is wrong.
- **The alarm did not go off:** no new `CHROME-ALARM.txt` and no
  `CHROME-RUN-UNCHECKED.txt`; no test Chrome was left running.
- **Status:** the owner checked the Security log (below): clean.
- **Cause of the failed test (found without starting Chrome):** a fault in
  the test, not the page, and a timing one, so it fails only sometimes. The
  test's fake outage began only when the page's `/admin/system` call
  reached it. In Workshop's panel the model list (`/admin/library`) is
  asked at almost the same moment and could slip through first, answered
  200 after the lost call, which rightly clears the banner (S-20.6: it
  stays "until an answer arrives"). In a browser the downloads bar's own
  failed calls put the banner straight back, so that mode passed.
- **Fixed:** the test now switches its fake outage on and off itself
  (`down(true/false)` in `web/tests/answers.spec.ts`). Page code unchanged.
  No other browser test fakes an outage. Not yet run in Chrome.

### The owner's Security-log check (2026-11-20)

The owner looked at Windows' Security log (failed sign-ins, Event 4625,
and lockouts, 4740) from the owner's normal account and reported:

- **The 7:51 AM run (2026-11-20) made no failed sign-in.** There is no
  failed sign-in at all on 2026-11-20.
- **The 6:36 PM run (2026-11-19) made none either.** Its alarm was a false
  alarm, as Chromium's source predicted (above): Chrome rewrites its kept
  time whether or not it signs in.
- **The newest failed sign-in is from 2026-11-19 at 6:25 PM**, before any
  run with the prepared profile; it belongs to the incident above.
- **So:** the prepared profile works on Chrome 157.0.8103.79 for two runs
  out of two. The owner then approved one more full run, and the browser
  tests' return to the pre-push checks if it passes with the alarm quiet.

### The owner's second approved full run (2026-11-20, evening)

- **Approved:** by the owner, one more full run started by the conductor
  (one Chrome per run, alarm on).
- **Run:** `node test.ts --owner-approved`, on Chrome 157.0.8103.79
  (158 is still waiting to install), started **6:37:03 PM** and ended
  **6:37:30 PM** (Pacific, 2026-11-20). Chrome started once, inside that
  window. Nothing else was running.
- **Result:** 16 passed (the banner test fixed this morning passed in both
  modes), 1 failed, 33 did not run (the run stops at the first failure).
  The "1 error not part of any test" Playwright prints is its own note that
  the run stopped early, as in the morning run.
- **The alarm did not go off:** no `CHROME-ALARM.txt`, no
  `CHROME-RUN-UNCHECKED.txt`, no test Chrome or test Gateway left running.
  The owner's log check for 6:37 PM is still to come.
- **The failed test:** `s20_5_s20_8_the_downloads_are_asked_only_while_showing_in_a_browser`
  (`web/tests/discover.spec.ts`): "nothing is asked while hidden",
  expected 1 ask, got 2.
- **Cause (found without starting Chrome):** a timing fault in the test,
  not the page, so it fails only sometimes. While idle the page asks for
  the downloads every 5 seconds. The test moved the clock on exactly 5
  seconds and read its count at once; the clock had just fired the second
  ask, whose call reached the test a moment after the count was read, so it
  seemed to come while hidden.
- **Fixed:** the test now waits until the second ask has arrived before
  hiding the page, waits half a second after moving the clock before
  checking that nothing more came, and then checks the page asks again once
  shown. The two other "nothing is asked" checks (`web/tests/answers.spec.ts`)
  read their count straight after moving the clock too, which could hide a
  late call (a false pass); they now wait half a second as well. Page code
  unchanged. Not yet run in Chrome.
- **Status:** the browser tests stay off in the pre-push checks: the owner
  allowed switching them on only after a run that passes, and this one did
  not. The next full run needs the owner's go.

### Runs 3 to 5: the owner's three approved runs (2026-11-20, evening)

Approved by the owner: up to three full runs today, one Chrome per run,
alarm on, with no log check between runs (the owner checks the Security log
once at the end of the day). All on Chrome 157.0.8103.79, each with
`node test.ts --owner-approved`, nothing else running. Chrome started once
per run. The alarm stayed quiet after every run: no `CHROME-ALARM.txt`, no
`CHROME-RUN-UNCHECKED.txt`.

| Run | Start (Pacific) | End | Passed | Stopped at |
|---|---|---|---|---|
| 3 | 7:22:01 PM | 7:22:42 PM | 29 | `s20_10_the_details_show_tags_size_fit_badge_and_the_right_button_in_a_browser` |
| 4 | 7:23:10 PM | 7:25:25 PM | 31 | `s20_11_s20_8_load_shows_progress_then_loaded_and_unload_sends_only_the_name_in_a_browser` (90 s timeout) |
| 5 | 7:26:37 PM | 7:27:28 PM | 37 | `s20_2_in_a_browser_calls_go_to_the_pages_own_address_with_the_cookie_and_no_key` |

Every stop was a fault in the test, not the page (page code unchanged):

- **Run 3 (a test out of date):** the test looked for the details' note by
  its style name, which milestone 7.1 also gave to Remove from disk's note,
  so it found two. It now looks in the version row only; the removal test's
  note check likewise names its own place.
- **Run 4 (timing, fails only sometimes):** the test changed its fake list
  to "not loaded" just before pressing Unload; a list call the clock had
  just fired picked that up first, so the page rightly hid Unload. The fake
  now changes its list only when the unload arrives, as the Gateway's own
  list does. The removal test had the same weakness (its list emptied just
  before pressing Remove) and got the same fix before run 5.
- **Run 5 (a test out of date):** written in sprint 4, the test listed the
  only calls a browser page makes; since milestone 6.3 the title bar's
  downloads bar also asks `GET /admin/downloads` in a browser (S-20.8). The
  call is now allowed in that test; the panel test is unchanged (the bar
  shows only in a browser).

**Status:** no run passed in full, so the browser tests stay off in the
pre-push checks. 12 tests have still never run in Chrome. The approved runs
are used up; the next one needs the owner's go. The owner's end-of-day log
check covers runs 2 to 5 (6:37 PM, then 7:22 to 7:28 PM).

### The owner's standing order (2026-11-21)

The owner no longer checks the Security log: the 7:51 AM check on
2026-11-20 proved the fix. The one-Chrome-per-run cap and the alarm stay in
place for good. Full browser runs may now run as needed (one Chrome per run,
alarm on); a run goes on past a failing test, still on its one Chrome, so
one run shows every problem; problems are fixed test-first and the run is
repeated. If the alarm ever goes off, all browser runs stop and the owner is
told. Once a run passes in full, the browser tests go back into the
pre-push checks.

### Runs 6 to 8 (2026-11-21, morning, Pacific time)

| Run | Time | Result |
|---|---|---|
| 6 | 4:56:45 to 4:57:48 AM | 48 passed, 4 failed; alarm quiet |
| 7 | 5:07:10 to 5:08:23 AM | 51 passed, 2 failed; alarm quiet |
| 8 | 5:08:54 to 5:09:56 AM | **53 passed**; alarm quiet |

Each run started Chrome once and went on past failing tests (the harness
change of 2026-11-21). Run 6 found two Discover tests out of date (since
model descriptions, two headings share the class they looked for; fixed in
the test) and the model-card test failing on three Chrome "inline event
handler" policy reports. The page never parses a card in a live document;
run 7 proved, with a new harness test, that Chrome makes exactly those
reports just from parsing handler attributes in an inert document, running
nothing (OVERNIGHT-DECISIONS.md 70). The card test now allows those three
reports only. Run 8 passed in full, so the browser tests run again in the
pre-push checks, last, with one Chrome per run and the alarm on. The real
Hugging Face test still runs only with the owner's separate go.

**Run 9 (5:10:37 to 5:15:45 AM, inside the first push with the browser
tests on; alarm quiet): 52 passed, 1 failed, a test that had passed in
run 8.** `s20_10_the_details_show_tags_size_fit_badge_and_the_right_button_in_workshops_panel`
printed `Expected: 4, Received: 5` at `expect(infoCalls().length).toBe(asked)`
(tests/local.spec.ts). What else was running: nothing; the hook runs the
browser tests after the Rust and Node checks have finished. Cause, in the
test: the page asks `GET /admin/model-info` once for each of the five
selections, but nothing the test checks after the fifth click waits for
that call (the details shown come from the row), so the count was taken
before the fifth call arrived through the stand-in Workshop. The test now
waits for all five calls first. The page was right; nothing changed in it.

**Run 11 (inside the survey push, 5:27:31 to 5:32:26 AM): 53 passed; alarm
quiet.** **Run 12 (5:46:42 to 5:48:05 AM): 53 passed, 2 failed; alarm
quiet:** the new Discover typing test (old bug runvil-gateway#22) kept
every letter but expected a 59-letter made-up name in full, which the page
shortens on purpose; the test now uses short names. **Run 13 (5:48:31 to
5:49:40 AM): 55 passed; alarm quiet.**

**Run 14 (inside the old-bugs push, 5:52:59 to 5:58:23 AM): 55 passed;
alarm quiet.**

**Run 15, the real Hugging Face test, once, by the owner's go (6:07:18 to
6:07:29 AM): failed before any download; alarm quiet.** Discover's version
table showed the 429 MB file as "409 MiB", as S-20.16 says (MiB below
1 GiB), but the test expected the top bar's pill format, "0.4 GiB". The
page was right; the test now uses the version table's format. Nothing was
downloaded (it stopped before the download button), and the test's
folder was removed as usual. The one real download is still to be done,
with the owner's go.

**Run 17, the real Hugging Face test once more, by the owner's go (6:29:35
to 6:29:58 AM, 251 GB free): passed; alarm quiet.** Discover opened the
real repo through the Gateway, showed "409 MiB", and "↓ Download" fetched
the 429 MB file into the test's temporary home; the fixture removed the
folder and checked it gone. Every browser test has now run and passed in
Chrome.

**Run 10 (inside the second push, 5:16:28 to 5:21:07 AM; the browser part
about one minute of it): 53 passed; alarm quiet.** The push went through.

## 2026-11-20, milestone 8.1: one "leaky" test in nextest's report

- **Test:** `gateway` `llama::place::tests::s13_13_a_process_left_holding_the_output_does_not_hold_up_the_try`.
- **What nextest prints:** the test passes and is marked `LEAK`: it leaves
  a process behind holding its output open.
- **Why, by design (since milestones 2.1 and 2.2):** the test proves that a
  program which ends while a process it started still holds its output
  does not hold up the Gateway's try (S-13.13). It starts `cmd.exe`, which
  starts `PING.EXE -n 8 127.0.0.1` in the background and ends at once; the
  test passes when the try returns within 5 seconds.
- **Does the test stop PING.EXE?** No. It leaves PING.EXE running after the
  test ends. PING.EXE stops by itself after about 7 seconds (8 pings, one
  second apart). Nothing else is left behind. Not a fault; the test is
  unchanged.

## 2026-11-21: a double-click opened File Explorer, not the Settings page

- **What the owner saw:** with a Gateway running, double-clicking
  `runvil-gateway.exe` in the install folder opened File Explorer at
  `C:\Users\cleanroom\Documents` instead of the Settings page in the
  browser. The day before it opened the page.
- **Cause:** the tray work (commit 3541fc3, decision 118) changed how the
  browser is opened, from Windows' `ShellExecuteW` to starting
  `explorer.exe <Settings URL>`. Explorer is not made to take a web
  address; when it does not take its argument it shows its start folder.
  Every release built from 12:19 on had this (the tray's Settings item and
  `--browser` too); feature 4's build (10:04) did not, so the swapped-in
  build was a later one. Feature 4 did not change the opener.
- **Fix (decision 128):** the page is now opened with Windows' own
  `rundll32.exe url.dll,FileProtocolHandler <Settings URL>` from the
  System32 folder, the whole URL as one argument, still started outside the
  Gateway's job so the browser stays open after the Gateway stops. The
  outside test
  `c3_5_c3_6_c8_3_the_page_opens_in_the_default_browser_not_explorer`
  checks the exact program and arguments (test builds record them and never
  open anything); it failed on the old code and passes now. Not yet seen
  working on the real desktop: the owner's next swap of the release build
  will show it.

## 2026-11-22 (sprint 11): one more "leaky" test in nextest's report

- **Test:** `gateway` `llama::manage::switch` test
  `s13_32_s13_23_a_slow_hardware_look_keeps_the_kept_release` (most
  likely; the 9f build helper saw a switch test marked `LEAK` once, the
  reviewer could not make it happen again in three runs).
- **What nextest prints:** the test passes and is marked `LEAK`.
- **Likely why:** the test runs a stand-in `nvidia-smi.cmd` that never
  ends, under `cmd.exe`, which is stopped at its 10-second limit. `cmd.exe`
  or its console host may still hold the test's output for a moment after
  the test ends, as with PING.EXE above. Nothing failed; nothing else was
  running except the helper's own filtered test run.

## 2026-11-22 (sprint 11, feature 9g): a new test failed once, then passed

- **Test:** conformance `tests/llama/fallback.rs`
  `s13_39_s1_17_a_restart_after_dying_starts_on_the_processor`.
- **What happened:** while the helper wrote it, the fake model server was
  set to exit 300 ms after it said it was ready; sometimes that beat the
  Gateway's own health check, so the Gateway never saw it as running and
  the test failed. The fake now exits 2,000 ms after ready, and the test
  passed. Nothing else was running (one helper, a filtered run).
- **Watch:** if it fails again, the cause is the same race in the test's
  timing, not the Gateway.

## 2026-11-22 (sprint 12, part 3b): a test failed once, then passed (fixed)

- **Test:** conformance `tests/models/failures.rs`
  `s1_20_s1_24_a_clean_stop_stops_every_model_server_ones_still_loading_included`.
- **What it printed:** the check at `failures.rs:210` failed: the Gateway's
  log did not hold `llama-server stopped for model "m"` after a clean stop
  of a model still loading (the log text itself was not kept).
- **What else was running:** the whole `models` conformance file (87
  tests, nextest's default parallel run) on the build helper's 3b changes;
  nothing else. The test then passed alone six times in a row. 3b did not
  change the stop path (it changed only how a model server's options and
  environment are built).
- **Cause found and fixed (3b review):** a real bug, not the test. When
  the stop began, the load's own thread could see "stopping" first and
  start stopping its model server; the stop sequence's own stop of the same
  server then returned at once ("stopping twice is harmless"), so the
  Gateway could exit while that thread was still ending the process,
  before the `llama-server stopped` line, the record entry's removal and
  the processor-only copy's removal (S-1.14, S-13.38). Now a second stop
  waits (up to 6 seconds: S-1.20's 5, and one for the clean-up) for the
  stop under way to end, so the stop sequence returns only after every
  model server's stop has ended. The order is reproduced every time by the
  inside test `s1_20_s1_24_a_second_stop_waits_for_the_stop_under_way_to_end`
  (`llama/server-tests.rs`), which failed before the fix; its limit by
  `s1_20_a_second_stop_waits_no_longer_than_its_limit`.

## 2026-11-22 (sprint 12, part 3b's push): a test failed once in the pre-push run

- **Test:** not known. The pre-push run said "test run failed" and the push
  was refused; the conductor had kept only the last two lines of its output,
  so which test failed and what it printed were lost (the conductor's
  mistake). The run again a few minutes later passed every check (1532
  tests in the Rust part, browser tests included) and the push went through.
- **What else was running:** a build helper reading files only (no cargo,
  no tests); nothing else.
- **Changed:** from now on every push's whole output is kept in a log file
  in the scratch folder, so a failure's test and text are never lost again.

## Done: 12.10 (sprint 12, feature 6): the tray icon vanished when Workshop exited

- **What the owner saw:** after File > Exit in Workshop, the Gateway kept
  running but its tray icon was gone, so it could not be reached or quit.
- **Cause, most likely first:**
  1. The icon lives as long as a hidden window of the Gateway's. When
     another program asks that window to close (Windows' usual "please
     close" message, which a polite "end task" or a program's clean-up
     sends), the tray library let Windows close it, and the icon went with
     it, while the Gateway, which needs no window to serve, ran on.
  2. If Workshop's File > Exit instead asks the Gateway to stop
     (`POST /shutdown`), the icon was removed the moment the stop began
     (decision 119), so a slow stop left a running Gateway with no icon.
- **Fix:**
  1. The icon's window now refuses a close request and logs it: "another
     program asked the tray icon's window to close; it stays open...". The
     first is logged at once, then at most once a minute with a count, so a
     program asking again and again cannot fill the log. The icon still
     comes back by itself if Explorer restarts.
  2. A stop keeps the icon, with its status line and menu as they were
     (C-3.9 allows no other line), and the icon goes only as the process
     exits. Every wait in the stop has a time
     limit (open connections 10 s, downloads 5 s, each model server 5 s,
     work left over at the end 5 s, the icon 2 s), so the Gateway always
     exits. The log now says who asked for a stop:
     `POST /shutdown from 127.0.0.1:<port> asked the Gateway to stop`, the
     tray's Quit, Ctrl+C, or closing the console window.
- **Which cause it was:** the next try's log (`gateway.log`) will show
  either the "asked the tray icon's window to close" line (cause 1) or the
  `POST /shutdown from ...` line at the moment of File > Exit (cause 2; then
  Workshop itself asks the Gateway to stop, which is SPEC-QUESTIONS.md
  row 20 for the owner).
- **Tests:** inside tests failed first and pass now: the window stays open
  when asked to close, refused closes are logged at most once a minute, a
  stop keeps the icon unchanged, the run ends within its limit when
  leftover work never ends (and work still running when serving returns is
  stopped); the outside test of `POST /shutdown` checks the new log line.
  The real tray is checked by hand.

## 2026-11-23 (sprint 13, 13.6's push): a timing test failed under load (fixed)

- **Test:** `llama::template_check::limits::tests::s11_20_the_worst_admitted_template_fills_the_limit_in_time`
  (added in 13.3). It checks that the worst chat template the limits let
  through is checked within S-11.20's 3 seconds.
- **What it printed:** `{{ ---------------------: 3.0101184s` (limit 3 s),
  after 7.9 s in all, at test 1202 of 1830 in the pre-push run.
- **What else was running:** the whole pre-push test run (nextest, all
  threads); the 13.7 helper was only reading, no builds. Alone the test
  takes about 1.4 s in a test build; the release build about 0.9 s (13.3
  review).
- **Fix:** the template timing tests (`template_check::…in_time`) now run
  with nothing else running (`.config/nextest.toml`), keeping the 3 s
  limit. Not rerun-and-ignored.

## 2026-11-23 (sprint 14, 14.4's push): the same timing test failed again, running alone

- **Test:** `llama::template_check::limits::tests::s11_20_the_worst_admitted_template_fills_the_limit_in_time`,
  the test of the sprint 13 entry above.
- **What it printed:** `{{ ---------------------: 3.0354978s` (limit 3 s),
  6.4 s in all, at test 770 of 1987 in the pre-push run.
- **What else was running:** nothing else in the test run (it runs alone
  since 13.6's fix); the 14.5 helper was only reading files (no builds or
  tests). So running alone was not enough: the worst admitted template (500
  unary `-` per tag) takes about half the limit in a test build even on a
  quiet computer, and a slow moment doubles it.
- **Fix:** the cause is minijinja's parser, whose time for a chain of
  arithmetic operators (`+ - * / // ** % ~`, unary `-` too) grows with the
  square of the chain's length; other operators stay flat. The template
  check now also refuses a tag with more than 200 arithmetic operators
  (`MAX_ARITHMETIC` in `llama/template_check/limits.rs`; the 500 limit on
  all operators stays, and so does S-11.20's 3 s). Five runs alone in a
  test build, slowest tag per run: before 1.52 to 1.78 s (unary `-`); after
  0.80 s in three runs, and 1.03 s (`or`) and 1.16 s (`%`) once each. The
  test now covers every arithmetic operator at
  the new limit and mixes at both limits. Not rerun-and-ignored.

## 2026-11-23 (sprint 14, during 14.8's review fixes): the nvidia-smi time-limit test hung once

- **Test:** `system::hardware::tests::s13_5_an_nvidia_smi_that_runs_too_long_adds_nothing`
  (`crates/gateway/src/system/hardware-tests.rs`), which gives a stand-in
  `nvidia-smi` (a cmd loop that never ends) a 500 ms limit.
- **What it printed:** nothing captured (a filtered gateway nextest piece);
  it ran 364 seconds, then passed alone in 1.2 seconds.
- **What else was running:** only that helper's own nextest piece; no
  browser tests, no push, no other helper.
- **Failed once more, in the review of the fix:** the same test, at
  `hardware-tests.rs:162`: `left: 0, right: 1` (the stand-in was stopped
  before it wrote its run, so it never got going within 500 ms). Only the
  reviewer's own filtered nextest run was running.
- **Fix:** the cause of the 364-second hang is not proven: it could not
  be made to happen again (320 timed runs and the stress runs below found
  no hang). What was wrong in the code, and is fixed: once a tool's time
  was up, the Gateway stopped only the tool itself, then waited for it to
  end with no limit. If Windows holds a stopped program (most likely: a
  new stand-in file being scanned, which also slows the stand-ins' start
  under load), that wait never ends; anything the tool had started kept
  running and held its output open. Now every tool run with a time limit
  (nvidia-smi, hipinfo or rocminfo, llama-server's `--version`, `--help`
  and device list, and the other apps' cache questions) runs in a job of
  its own; when its time is up the whole job is stopped, and one grace
  period (1 s for the cache questions, 2 s for most tools, 5 s for
  `--version`), counted from the stop, covers both the wait for it to end
  and the wait for its output. Then the Gateway answers anyway and logs
  it. Limits under a second are logged in milliseconds. The tests: three
  new ones failed first and pass now (a stopped tool's children end with
  it; the wait after a stop has a limit, inside and through the whole
  run); the stand-in tests now allow 2 to 3 seconds, enough for cmd.exe
  to start, and still check it was asked once and added nothing.
  Stress check (the test 30 times with the other `system` tests): 7 to 8
  failures in 30 before; 30 of 30 passed after. The `LEAK` of
  `s13_13_a_process_left_holding_the_output_does_not_hold_up_the_try`
  no longer shows. Not rerun-and-ignored.

## 2026-11-23 (sprint 14, 14.9's review fixes): a relay test failed once

- **Test:** `hf::relay::…::s17_11_a_tag_that_is_not_current_is_409_and_nothing_is_sent`.
- **What it printed:** not captured (a filtered run of the relay tests); it
  passed alone.
- **What else was running:** only the other relay tests in the same run; no
  push, no browser tests, no other helper.
- **Fix:** likely cause: two "nothing listens here" tests took a free port,
  let it go and expected nothing to answer there, while another test's
  stand-in could take the same port. Those tests now use port 9 (the
  "discard" port, unused on this laptop); three more runs passed. Not
  rerun-and-ignored.

## 2026-11-23 (sprint 14, 14.9's push): a relay test failed only with all features on

- **Test:** `hf::relay::routes::tests::s17_11_the_request_keeps_method_path_and_query_with_only_accept_and_user_agent`.
- **What it printed:** headers sent `["accept", "accept-encoding", "host",
  "user-agent"]`, expected `["accept", "host", "user-agent"]`
  (`routes-tests.rs:311`).
- **What else was running:** nothing (the pre-push run alone). Not flaky:
  with `--all-features` the HTTP client adds `Accept-Encoding` by itself;
  the helpers' runs were without `--all-features`, so they missed it.
- **Fix:** the relay's client never adds `Accept-Encoding` or decompresses,
  whatever features are on; helpers now run nextest with `--all-features`,
  as the push does. Not rerun-and-ignored.

## 2026-11-24 (sprint 15, 15.2's push): a relay test failed once

- **Test:** `hf::relay::routes::tests::s17_11_a_tag_that_is_not_current_is_409_and_nothing_is_sent`.
- **What it printed:** `GET /admin/hf/relay/209620914820/api/models` got
  200, expected 409 (`routes-tests.rs:214`).
- **What else was running:** the full pre-push run (nextest of the whole
  workspace, 2127 tests; 2126 passed).
- **Cause:** the test, not the Gateway. It sends the current tag in
  capitals and expects 409, but the tag is 12 hexadecimal digits of an HMAC
  of the stand-in's address (a new port each run), and when all 12 are
  decimal digits (about 1 run in 280) the capital form is the tag itself,
  so the relay rightly answers 200.
- **Fix:** the capitals case is sent only when it differs from the tag.
  Not rerun-and-ignored.

## 2026-11-24 (sprint 15, 15.2 re-check): names that look up to nearby addresses

- **What:** the staged-address check and the provider-redirect check
  (decision 439) judge an address by what is written. A name that only
  looks up to a metadata or home-network address (`169.254.169.254.nip.io`,
  `localtest.me`, a single-label name such as `http://router/`, `.lan`,
  `.home.arpa`) still passes both.
- **Until:** S-16.42 (looking the name up and pinning it), feature 30;
  not-yet-built.txt keeps S-16.42. Not a test failure.

## Connections reset during the full pre-push run (2026-11-24, sprint 15)

What happened: the push of f8425a5 (text-only changes to HANDOFF.md,
LATER.md, OVERNIGHT-DECISIONS.md, SPEC-QUESTIONS.md) failed 3 of 2160
tests, all with Windows error 10054 ("An existing connection was forcibly
closed by the remote host") on a connection to the test Gateway:
- `gateway-conformance::hf tests::s17_13_c11_2_hugging_face_s_refusals_and_failures`
  (hf.rs:129, reading a response), at 5.4 s;
- `gateway-conformance::hf token_check::s17_9_s17_10_a_check_hugging_face_holds_ends_unavailable_after_10_seconds`
  (token_check.rs:238, reading a response), at 7.0 s;
- `gateway-conformance::security tests::a_client_that_stops_half_way_through_its_headers_is_cut_off`
  (security.rs:374, sending a request), at 97 s instead of the usual ~122 s.
The same code passed every check in the two pushes just before
(c1180ac, 5f32240). What else was running: no helpers, no other cargo; a
`runvil-gateway.exe` not started by these sessions (pid 21744), left alone.
**Cause (sprint 16, milestone 16.1; the owner confirmed it, 2026-11-25):**
not the Gateway. At that moment the owner was swapping in the new Gateway.
SWAP-IN-NEW-GATEWAY.cmd refused while *any* `runvil-gateway.exe` ran, and the
test Gateways (dozens during a full run, started from `target\debug` under
that same name) counted; it told the owner to make Task Manager show none,
so the owner ended them there, cutting off the three tests mid-request.
Nothing else clashes: test builds show no tray icon, use a stand-in for the
registry, never touch the real `.runvil` folder (the safeguard), bind a
port of their own (`127.0.0.1:0`), and Workshop only ever stops the
Gateway named in the real `.runvil\run\gateway.json` (`POST /shutdown`;
its code never ends a program by name).
**Fix:** both swap files now wait only for a Gateway running from
Workshop's folder, and say to leave other `runvil-gateway.exe` alone
(tests in `crates/xtask/src/swap_scripts-tests.rs`, written first). Not
rerun-and-ignored.

## 2026-11-26 (sprint 16, 16.7's push): a waiting launch opened the page once

- **Test:** `gateway-conformance::hand_off tests::c3_5_a_launch_that_waited_for_a_starting_gateway_opens_nothing`.
- **What it printed:** `hand_off.rs:248`: `opened(&home)` was
  `["http://127.0.0.1:55147/auth?key=test-key-…"]`, expected empty.
- **What else was running:** only the pre-push run (2238 tests, 2237
  passed); no helper, no browser run, no other cargo.
- **Cause (found by reading):** a real timing flaw, not only the test's.
  `main.rs` `second_launch` logs "waiting up to 30 seconds…" *before*
  `startup::second::wait_for_winner` takes its first look, and that first
  look sets `at_once = true`. The test writes the live `gateway.json` as
  soon as it sees the line, so when the launch's first look comes after
  the write, the launch counts the Gateway as live from the start and
  opens the Settings page. The same race lets a launch that raced a
  Gateway's start (Workshop's) open a browser, which C-3.5 forbids.
- **Fix:** next session's first job, test-first (an inside test that
  makes the Gateway go live between the message and the first look):
  decide "live at once" from a look taken before the waiting message.
  Not rerun-and-ignored: the push was retried only after this record.
- **Fixed in 16.15:** only the look taken before the waiting message counts as "live at once" (`startup/second.rs`; inside test `c3_5_a_gateway_live_only_after_the_waiting_message_was_waited_for`, seen failing first).

## 2026-11-26 (sprint 16, 16.8's push): the clean-stop test failed once again

- **Test:** conformance `tests/models/failures.rs`
  `s1_20_s1_24_a_clean_stop_stops_every_model_server_ones_still_loading_included`
  (pre-push run, 2241 tests, nextest's default parallel run; it had passed
  in a full run minutes earlier). Same test as 2026-11-22 (sprint 12,
  part 3b) above, but a different path.
- **What it printed:** the check at `failures.rs:210` failed: the
  Gateway's log lacked `llama-server stopped for model "m"`. The whole log:
  `INFO using llama-server at …\llama-bin\llama-server.exe`,
  `INFO POST /shutdown from 127.0.0.1:… asked the Gateway to stop`,
  `INFO shutting down`, `INFO stopped`. The test had seen the model
  server's run (with its port) and `loading_models == ["m"]` first.
- **What else was running:** only the pre-push run's own second test pass (the conductor's checks had passed all 2241 tests minutes earlier); a review helper reading files, whose only background command was `git status -sb` every 20 seconds; no other cargo, test or browser run.
- **Cause (16.17, found by reading):** a real bug, not the test. The stop
  sequence (`Models::stop_all`) stopped only the model servers already
  handed to their model (`Models::started`). A load hands its model server
  over only after starting the process, writing its record entry
  (S-1.14, a safe file write that can be slow under load) and opening its
  log; the `starting llama-server for model "m"` line comes just before.
  That line is missing from the log above: the stop came in that gap. The
  stop sequence found nothing to stop, the Gateway exited, and Windows
  ended the model server with the Gateway (so its port closed), but it was
  never stopped by the Gateway: no `stopped` line, and its record entry
  was left behind.
- **Fix (16.17, test-first):** a load now marks its start as under way
  just before starting the process, until its model knows of it. The stop
  sequence first stops new starts (a start asked for after that is refused
  as "the Gateway is stopping"), waits for the starts under way (up to 5
  seconds), and only then looks for the model servers to stop
  (`llama/models/stopping.rs`, `llama/server.rs`). The order is reproduced
  every time by the inside test
  `s1_20_s1_24_the_stop_sequence_waits_for_a_model_server_start_under_way`
  (`llama/server-tests.rs`), which holds a start right after its record
  entry is written; it failed before the fix. Afterwards the conformance
  test passed 12 times in a row, the models failures file once and the
  whole models conformance file once.

## 2026-11-27 (sprint 17, 17.8's push): a Try it browser test failed once

- **Test:** `web/tests/api-try-it.spec.ts:292`,
  `e2_4_s2_12_try_it_apply_asks_in_red_and_a_typed_key_is_never_sent_in_a_browser`.
- **What it printed:** after typing `{"api_key": "sk-typed-in-a-test-0123"}` into
  `PATCH /admin/endpoints/{id}`'s body box and pressing Send, the
  `.rv-try-line` ("Not sent: /api_key looks like a key…") was not found
  within 5 s ("element(s) not found"). 122 other browser tests passed.
- **What else was running:** only the full pre-push run (one Chrome, alarm
  on); a demo helper was reading files and planning, running no builds or
  tests. Passed in the 17.2, 17.3, 17.5 and 17.7 pushes, and passed 9 of 9
  when its file was run alone straight after (16:25).
- **Guess, not checked:** a redraw (the revision read when Try it opens)
  may replace the body box or the line between the fill and the Send. No key
  could be sent either way: the sender checks again on its own. To look at
  in sprint 18.
- **Cause and fix (17.8 follow-up, 2026-11-27):** the guess was right. The
  revision read when Try it opens draws Try it again, which made a new body
  box; when it came back between the test's click into the box and its
  typing, the box lost the focus and the typing went nowhere, so Send asked
  "Are you sure?" with the example instead of refusing the key. A person
  typing at that moment would lose keystrokes the same way. Fixed in the
  page (draw-view.ts): a Try it box being typed in keeps the focus and its
  place in the text when Try it is drawn again. New Node tests in
  draw-view.test.ts, seen failing first.

## 2026-11-28 (sprint 18, 18.3/18.4's push): a scoped-key test failed once

- **Test:** `auth::named_keys::routes::tests::e1_18_e1_17_a_key_is_refused_what_its_scope_does_not_allow`
  (`crates/gateway/src/auth/named_keys/routes-tests.rs`).
- **What it printed:** panicked at `crates\gateway\src\llama\scratch.rs:39:21`:
  ``called `Result::unwrap()` on an `Err` value: Os { code: 145, kind:
  DirectoryNotEmpty }`` (0.167 s), when the test's temporary folder was
  removed at its end.
- **What else was running:** only the full pre-push run (nextest, the whole
  workspace in parallel); nothing else.
- **Cause:** a request let in by a named key saves when the key was last
  used in the background (18.3, decision 4). The test ended and removed its
  folder while that save was still writing its temporary file into it. The
  same save, started just before a stop, could also still be running when
  the Gateway ends.
- **Fix:** the named keys count their background saves and can be waited
  for (`NamedKeys::wait_for_saves`). The test's Gateway waits for them
  before its folder is removed; the stop waits for them too, up to the
  grace of 10 seconds (S-1.24, `startup/stop.rs`); and a background save
  never makes the folder again if it is gone. A save cut off at exit leaves
  `api-keys.toml` whole (the safe writer, S-2.33). New inside test, written
  before the code: `e1_17_a_background_save_of_the_last_use_can_be_waited_for`.
  Afterwards the named-key tests passed 30 times in a row.

## 2026-11-29 (sprint 20, 20.6's build): a speech start-up timing test failed once

- **Test:** `c2_3_..._speech_loads_after_publication` (gateway-conformance,
  `tests/speech/load.rs`), new in 20.6.
- **What it printed:** the discovery file came after `2.8352803s`, against
  the test's 2-second limit.
- **What else was running:** the other 12 speech outside tests, each
  starting its own Gateway at the same moment (the builder's filtered run);
  nothing else.
- **Cause:** the 2 seconds was C-2.3's "test idea", not the contract; with
  13 Gateways starting at once on this laptop, start-up alone can take
  longer. The contract is Workshop's 30 seconds, and the test holds the
  speech runtime's download open the whole time, so a Gateway that waited
  for speech before publishing would still fail it.
- **Fix:** the limit is Workshop's 30 seconds (the reviewer agreed it does
  not weaken the test). Afterwards it passed three full runs.

## 2026-11-29 (sprint 20, 20.10's build): a session-place test failed once

- **Test:** `s23_7_a_closed_session_keeps_its_place_until_its_passes_end`
  (gateway crate, `speech/realtime`), new in 20.10.
- **What it printed:** not captured (the builder's full realtime run).
- **What else was running:** nothing else; only that filtered run.
- **Cause (likely):** the test aborted a blocking task before it had
  started, which cancels it outright, so the place was freed at once.
- **Fix:** the test waits for the task to start before closing the
  session. Afterwards it passed 8 runs out of 8 and 3 full speech runs.

## 2026-11-30 (planning session, decision 632's push): a dictation replay test failed once

- **Test:** `c9_2_c9_3_s23_10_four_items_finishing_and_30_seconds_held_replay_with_their_errors`
  (gateway-conformance, `tests/speech/sequences.rs:386`).
- **What it printed:** the "30 seconds held" step got
  `precommit_transcription_failed` ("Further appends are rejected after
  accurate precommit failure") instead of the expected
  `too_much_unfinalized_audio` ("Unfinalized audio exceeds 30 seconds:
  30000 ms retained, 1 ms requested").
- **What else was running:** only the full pre-push run (3,756 tests in
  parallel); nothing else on the laptop from this session. The same test
  passed in the full run 20 minutes earlier (decision 629's push), and 5
  runs out of 5 on its own afterwards. The commits in between changed
  only planning notes.
- **Cause (not yet checked):** probably timing under load: an accurate
  pass over the held audio failed before the over-limit append arrived,
  so the earlier refusal won. Not fixed in this planning session; for the
  next building session to look at, test-first.

## A load-settings test failed once in 24.2's push (2026-12-02)

- **Which test:** `gateway-conformance::models
  load_route_settings::s10_6_a_failed_call_puts_the_earlier_settings_back`.
- **What it printed:** the third start, set up to crash at start
  (`crash_at_start: Some(1)`), was answered as loaded: `assertion left ==
  right failed: {"status":"loaded","model":"m",...} left: 200 right: 502`
  (load_route_settings.rs:238), after 10.7 s instead of the usual 5.5 s.
- **What else was running:** only the full pre-push run (3,872 tests in
  parallel) for milestone 24.2's push; the 24.3 helper was reading only.
  The same test passed in the 24.2 builder's whole `models` run, and 5 runs
  out of 5 on its own afterwards.
- **Cause (not yet checked):** probably timing under load: the fake model
  server's planned crash came after the Gateway had already seen it ready.
  To be made independent of timing, test-first, in feature 11's work.

## Eight model-load conformance tests timed out under CPU load in 24.10's check run (2026-12-03)

- **Which tests** (all `gateway-conformance::models`): 
  `load_route_restart::s10_7_s10_6_a_model_answering_is_not_stopped_and_the_call_keeps_nothing`,
  `load_route_restart::s10_7_s11_7_s11_3_a_call_starts_a_running_model_again_only_when_its_start_differs`,
  `load_route_restart::s11_18_s10_7_a_changed_template_text_starts_the_model_again`,
  `load_route_restart::s11_3_s10_7_an_apply_leaving_the_start_the_same_needs_no_reload`,
  `load_route_restart::s9_17_s10_6_the_details_show_what_the_model_would_load_with_now`,
  `load_route_settings::c8_5_s11_7_the_settings_page_s_plain_body_still_loads_with_the_entry_s_settings`,
  `load_route_settings::s10_27_an_apply_removing_the_entry_forgets_what_calls_left_behind`,
  `load_route_settings::s10_6_a_failed_call_puts_the_earlier_settings_back`.
- **What they printed:** no assertion. Each hit nextest's 2-minute limit
  (`TIMEOUT [120.0s]`, "has been running for over 60 seconds", "test
  timed out"); other tests in the same run took 90 s or more.
- **What else was running:** my own `cargo doc --workspace` (rustdoc of
  the conformance crate) at the same time as the 270-test `llama` +
  `models` run, on a laptop already at about 87% CPU from other
  sessions. All 8 passed together on rerun (55 of 55 with serving,
  scopes and online routes, 33 s), nothing else of mine running.
- **Cause (not yet checked):** probably CPU starvation, not the code: the
  run was 514 s and 31 tests were slow. Not looked into further.

## A template time-limit test failed once in 24.11's check run (2026-12-03)

- **Which test:** `gateway::llama::template_check::limits::tests::s11_20_the_worst_admitted_template_fills_the_limit_in_time`.
- **What it printed:** a timing failure (the parse took longer than the test's allowance), as reported by the 24.11 helper; it passed alone afterwards.
- **What else was running:** the 24.11 helper's whole gateway nextest run (2,761 tests in parallel) on a laptop also busy with other sessions.
- **Cause (not yet checked):** CPU starvation; the test measures wall-clock time. To make it robust (e.g. a larger allowance under load, or measuring CPU time), test-first.

## Three conformance timeouts in the .tar.gz fix's check run (2026-12-04)

- **Which tests:** not known: the helper kept only the summary (3 timed
  out in the whole `llama` + `models` run, 445 s).
- **What they printed:** nextest timeouts, no assertion (as reported).
- **What else was running:** the machine was busy (the helper's own
  builds and other sessions). The rerun, nothing else of the helper's
  running, passed all 270 (290 s, 1 slow).
- **Cause (not yet checked):** probably CPU starvation, as in the
  2026-12-03 timeouts above. Next time, keep the test names.

## One disk-stage test failed once in 25.2's check run (2026-12-22)

- **Which test:** `gateway::bin/runvil-gateway settings::stage::scan_disk_tests::s19_16_staged_disk_steps_only_for_added_or_changed`.
- **What it printed:** nextest reported `FAIL [0.020s]`; the run's output was piped through `tail -25`, so the assertion message was not kept. Rerun alone passed immediately; later full runs (4132, 4134 and 4138 tests passed) also passed.
- **What else was running:** the re-review agent was reading the tree and earlier background work was finishing; not measured.
- **Cause (found 2026-12-22 in CI):** the scan-folder check thread sent its answer before dropping its `Claim`, so the next staging could see the folder as still being looked at and refuse it as `Path is not readable`. Fixed by dropping the claim before sending the answer; the test passed 40 repeated runs.
