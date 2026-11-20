// Checks of Chrome's prepared test profile and the alarm (chrome-profile.ts),
// run by Node's own test runner without starting Chrome:
// `npm run test:profile`.

import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import {
  KEPT_LAST_CHANGE,
  checkProfile,
  makeProfile,
  raiseAlarm,
  refuseIfAlarm,
  removeProfile,
} from "./chrome-profile.ts";

/** Runs `body` with a new temporary profile, removed afterwards. */
function withProfile(body: (dir: string) => void): void {
  const dir = makeProfile();
  try {
    body(dir);
  } finally {
    removeProfile(dir);
  }
  assert.equal(existsSync(dir), false, "the profile folder is gone");
}

test("a new profile is a temporary folder with the answer already kept", () => {
  withProfile((dir) => {
    assert.ok(dir.startsWith(tmpdir()), `${dir} is in the temporary folder`);
    const state = JSON.parse(readFileSync(join(dir, "Local State"), "utf8"));
    assert.deepEqual(state, {
      password_manager: { os_password_blank: false, os_password_last_changed: KEPT_LAST_CHANGE },
    });
    assert.equal(KEPT_LAST_CHANGE, "9223372036854775807", "the largest 64-bit number, as a string");
    assert.equal(checkProfile(dir), undefined);
  });
});

test("the kept answer passes when Chrome adds its own settings beside it", () => {
  withProfile((dir) => {
    const path = join(dir, "Local State");
    const state = JSON.parse(readFileSync(path, "utf8"));
    state.password_manager.other = 1;
    state.browser = { last_redirect_origin: "" };
    writeFileSync(path, JSON.stringify(state));
    assert.equal(checkProfile(dir), undefined);
  });
});

test("the check fails when Chrome wrote a real time back, as it does after asking Windows", () => {
  withProfile((dir) => {
    const path = join(dir, "Local State");
    writeFileSync(
      path,
      JSON.stringify({ password_manager: { os_password_blank: false, os_password_last_changed: "13405000000000000" } }),
    );
    assert.match(checkProfile(dir) ?? "", /may have signed in to Windows/);
  });
});

test("the check fails when the answer says blank, is missing, or the file is gone or broken", () => {
  withProfile((dir) => {
    const path = join(dir, "Local State");
    for (const state of [
      { password_manager: { os_password_blank: true, os_password_last_changed: KEPT_LAST_CHANGE } },
      { password_manager: { os_password_last_changed: KEPT_LAST_CHANGE } },
      { password_manager: { os_password_blank: false, os_password_last_changed: Number(KEPT_LAST_CHANGE) } },
      {},
    ]) {
      writeFileSync(path, JSON.stringify(state));
      assert.notEqual(checkProfile(dir), undefined, JSON.stringify(state));
    }
    writeFileSync(path, "{ not json");
    assert.match(checkProfile(dir) ?? "", /cannot read/);
    rmSync(path);
    assert.match(checkProfile(dir) ?? "", /cannot read/);
  });
});

test("the alarm writes its file, throws, and then every start is refused", () => {
  const dir = mkdtempSync(join(tmpdir(), "rgw-alarm-"));
  try {
    const alarm = join(dir, "CHROME-ALARM.txt");
    assert.doesNotThrow(() => refuseIfAlarm(alarm));
    assert.throws(() => raiseAlarm("a test reason", alarm), /ALARM: a test reason/);
    assert.match(readFileSync(alarm, "utf8"), /a test reason/);
    assert.throws(() => refuseIfAlarm(alarm), /Browser tests stopped/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  assert.equal(existsSync(dir), false);
});
