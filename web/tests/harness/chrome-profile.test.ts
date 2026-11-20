// Checks of the browser-test run's one prepared Chrome profile and its alarm
// (chrome-profile.ts), run by Node's own test runner without starting
// Chrome: `npm run test:unit`.

import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import {
  type ChromeRun,
  KEPT_LAST_CHANGE,
  claimLaunch,
  finishRun,
  judgeRun,
  makeRun,
  markClosed,
  raiseAlarm,
  refuseIfAlarm,
  removeRun,
  runAt,
  startRun,
  windowsMicros,
} from "./chrome-profile.ts";

/** What Chrome 157 wrote at 6:36 PM: the password change (5:52:06 PM) plus one second. */
const CHROME_WROTE = "13439613127365810";
/** A time after that, when Chrome closed. */
const CLOSED_AT = new Date("2026-11-20T02:36:20Z");

/** Runs `body` with a new run folder, removed afterwards. */
function withRun(body: (run: ChromeRun) => void): void {
  const run = makeRun();
  try {
    body(run);
  } finally {
    removeRun(run);
  }
  assert.equal(existsSync(run.dir), false, "the run folder is gone");
}

/** Writes `passwordManager` as the profile's `password_manager` settings. */
function keep(run: ChromeRun, passwordManager: unknown): void {
  writeFileSync(join(run.profile, "Local State"), JSON.stringify({ password_manager: passwordManager }));
}

/** Runs `body` with a temporary folder for alarm files, removed afterwards. */
function withAlarmFolder(body: (alarm: string, unchecked: string) => void): void {
  const dir = mkdtempSync(join(tmpdir(), "rgw-alarm-"));
  try {
    body(join(dir, "CHROME-ALARM.txt"), join(dir, "CHROME-RUN-UNCHECKED.txt"));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  assert.equal(existsSync(dir), false);
}

test("a run is one temporary folder holding one profile with the answer already kept", () => {
  withRun((run) => {
    assert.ok(run.dir.startsWith(tmpdir()), `${run.dir} is in the temporary folder`);
    assert.equal(run.profile, join(run.dir, "profile"));
    const state = JSON.parse(readFileSync(join(run.profile, "Local State"), "utf8"));
    assert.deepEqual(state, {
      password_manager: { os_password_blank: false, os_password_last_changed: KEPT_LAST_CHANGE },
    });
    assert.equal(KEPT_LAST_CHANGE, "9223372036854775807", "the largest 64-bit number, as a string");
    assert.equal(runAt(run.dir).profile, run.profile);
    assert.equal(judgeRun(run), undefined, "Chrome never started: nothing to doubt");
  });
});

test("Chrome starts only once per run", () => {
  withRun((run) => {
    claimLaunch(run);
    assert.throws(() => claimLaunch(run), /already started once in this run/);
  });
});

test("windowsMicros counts microseconds since 1601 as Chrome does", () => {
  assert.equal(windowsMicros(new Date("2026-11-20T01:52:07.365Z")), 13439613127365000n);
  assert.equal(windowsMicros(new Date("1601-01-01T00:00:00Z")), 0n);
});

test("a run passes when Chrome closed cleanly and wrote what the source says a skipped check writes", () => {
  withRun((run) => {
    claimLaunch(run);
    keep(run, { os_password_blank: false, os_password_last_changed: CHROME_WROTE, is_biometric_avaliable: false });
    markClosed(run, CLOSED_AT);
    assert.equal(judgeRun(run), undefined);
  });
});

test("a run trips when Chrome started and closed but never wrote its answer back, as when it is killed", () => {
  withRun((run) => {
    claimLaunch(run);
    markClosed(run, CLOSED_AT);
    assert.match(judgeRun(run) ?? "", /never wrote its answer back/);
  });
});

test("a run trips when Chrome was cut off before closing, or the markers make no sense", () => {
  withRun((run) => {
    claimLaunch(run);
    assert.match(judgeRun(run) ?? "", /did not close cleanly/);
  });
  withRun((run) => {
    markClosed(run, CLOSED_AT);
    assert.match(judgeRun(run) ?? "", /closed but was never started/);
  });
  withRun((run) => {
    claimLaunch(run);
    writeFileSync(join(run.dir, "closed.txt"), "not a time");
    assert.match(judgeRun(run) ?? "", /cannot read when Chrome closed/);
  });
});

test("a run trips when the profile's answer was changed although Chrome never started", () => {
  withRun((run) => {
    keep(run, { os_password_blank: false, os_password_last_changed: CHROME_WROTE });
    assert.match(judgeRun(run) ?? "", /may have signed in to Windows/);
  });
});

test("a run trips on any answer other than ours or a skipped check's", () => {
  const tooLate = (windowsMicros(CLOSED_AT) + 2_000_001n).toString();
  for (const kept of [
    { os_password_blank: true, os_password_last_changed: KEPT_LAST_CHANGE },
    { os_password_blank: true, os_password_last_changed: CHROME_WROTE },
    { os_password_last_changed: CHROME_WROTE },
    { os_password_blank: false },
    { os_password_blank: false, os_password_last_changed: Number(CHROME_WROTE) },
    { os_password_blank: false, os_password_last_changed: "0" },
    { os_password_blank: false, os_password_last_changed: "-5" },
    { os_password_blank: false, os_password_last_changed: "013439613127365810" },
    { os_password_blank: false, os_password_last_changed: "9223372036854775808" },
    { os_password_blank: false, os_password_last_changed: tooLate },
    "not an object",
  ]) {
    withRun((run) => {
      claimLaunch(run);
      keep(run, kept);
      markClosed(run, CLOSED_AT);
      assert.match(judgeRun(run) ?? "", /may have signed in to Windows/, JSON.stringify(kept));
    });
  }
});

test("a run trips when Local State is gone or broken", () => {
  withRun((run) => {
    claimLaunch(run);
    markClosed(run, CLOSED_AT);
    const path = join(run.profile, "Local State");
    writeFileSync(path, "{ not json");
    assert.match(judgeRun(run) ?? "", /cannot read/);
    rmSync(path);
    assert.match(judgeRun(run) ?? "", /cannot read/);
  });
});

test("the alarm writes its file, throws, and then every start is refused", () => {
  withAlarmFolder((alarm, unchecked) => {
    assert.doesNotThrow(() => refuseIfAlarm([alarm, unchecked]));
    assert.throws(() => raiseAlarm("a test reason", alarm), /ALARM: a test reason/);
    assert.match(readFileSync(alarm, "utf8"), /a test reason/);
    assert.throws(() => refuseIfAlarm([alarm, unchecked]), /Browser tests stopped/);
  });
});

test("a run is unchecked until it finishes, so a run cut off stops the next one", () => {
  withAlarmFolder((alarm, unchecked) => {
    const run = startRun([alarm, unchecked], unchecked);
    try {
      assert.match(readFileSync(unchecked, "utf8"), new RegExp(run.dir.replaceAll("\\", "\\\\")));
      assert.throws(() => startRun([alarm, unchecked], unchecked), /Browser tests stopped/);
      // A worker checks only the alarm itself, not its own run's mark.
      assert.doesNotThrow(() => refuseIfAlarm([alarm]));
    } finally {
      removeRun(run);
    }
  });
});

test("finishing a clean run removes it and its unchecked mark", () => {
  withAlarmFolder((alarm, unchecked) => {
    const run = startRun([alarm, unchecked], unchecked);
    claimLaunch(run);
    keep(run, { os_password_blank: false, os_password_last_changed: CHROME_WROTE });
    markClosed(run, CLOSED_AT);
    finishRun(run, alarm, unchecked);
    assert.equal(existsSync(run.dir), false);
    assert.equal(existsSync(unchecked), false);
    assert.equal(existsSync(alarm), false);
  });
});

test("finishing a doubtful run raises the alarm, keeps the unchecked mark and still removes the profile", () => {
  withAlarmFolder((alarm, unchecked) => {
    const run = startRun([alarm, unchecked], unchecked);
    claimLaunch(run);
    assert.throws(() => finishRun(run, alarm, unchecked), /ALARM: .*did not close cleanly/);
    assert.equal(existsSync(run.dir), false);
    assert.equal(existsSync(unchecked), true);
    assert.match(readFileSync(alarm, "utf8"), /did not close cleanly/);
  });
});
