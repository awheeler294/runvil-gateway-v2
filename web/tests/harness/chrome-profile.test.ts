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
  PORT_FILE,
  claimLaunch,
  closeAndMark,
  closerFor,
  endRun,
  endpointFrom,
  finishRun,
  judgeRun,
  makeRun,
  markClosed,
  raiseAlarm,
  readEndpoint,
  refuseIfAlarm,
  removeRun,
  runAt,
  startRun,
  waitForEndpoint,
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

// Since 2026-11-21 global setup starts the run's one Chrome and each test
// worker connects to it at the address Chrome writes into the profile; the
// run's teardown closes Chrome and only then judges the profile.

/** What Chrome writes into `PORT_FILE`: its port, then its own path. */
const PORT_TEXT = "61234\n/devtools/browser/0b6f1d2e-3c4a-4b5c-8d6e-7f8091a2b3c4";

test("the workers' address is Chrome's own port on 127.0.0.1 and its own path, nothing else", () => {
  const expected = "ws://127.0.0.1:61234/devtools/browser/0b6f1d2e-3c4a-4b5c-8d6e-7f8091a2b3c4";
  assert.equal(endpointFrom(PORT_TEXT), expected);
  assert.equal(endpointFrom(`${PORT_TEXT}\n`), expected);
  assert.equal(endpointFrom(PORT_TEXT.replace("\n", "\r\n")), expected);
  for (const odd of [
    "",
    "61234",
    "61234\n",
    "0\n/devtools/browser/abc",
    "65536\n/devtools/browser/abc",
    "061234\n/devtools/browser/abc",
    "port\n/devtools/browser/abc",
    "61234\n/devtools/page/abc",
    "61234\n/devtools/browser/",
    "61234\n/devtools/browser/abc?x=1",
    "61234\n/devtools/browser/abc@192.0.2.1",
    "61234\n/devtools/browser/abc\nmore",
    "61234 /devtools/browser/abc",
  ]) {
    assert.equal(endpointFrom(odd), undefined, JSON.stringify(odd));
  }
});

test("a worker reads the address only from its run's profile, and finds none before Chrome wrote it", async () => {
  await withRunAsync(async (run) => {
    assert.equal(readEndpoint(run.profile), undefined, "no Chrome yet");
    await assert.rejects(waitForEndpoint(run.profile, 300), /wrote no debugging address/);
    writeFileSync(join(run.profile, PORT_FILE), "not an address");
    assert.equal(readEndpoint(run.profile), undefined);
    const waiting = waitForEndpoint(run.profile, 5_000);
    setTimeout(() => writeFileSync(join(run.profile, PORT_FILE), PORT_TEXT), 200);
    assert.match(await waiting, /^ws:\/\/127\.0\.0\.1:61234\/devtools\//);
    assert.equal(readEndpoint(run.profile), await waiting);
  });
});

/** Runs `body` with a new run folder, removed afterwards. */
async function withRunAsync(body: (run: ChromeRun) => Promise<void>): Promise<void> {
  const run = makeRun();
  try {
    await body(run);
  } finally {
    removeRun(run);
  }
  assert.equal(existsSync(run.dir), false, "the run folder is gone");
}

test("Chrome is marked closed only when it closed by itself within the limit", async () => {
  await withRunAsync(async (run) => {
    await closeAndMark(run, async () => {});
    assert.equal(existsSync(join(run.dir, "closed.txt")), true, "a quick close");
  });
  await withRunAsync(async (run) => {
    let now = 0;
    await closeAndMark(
      run,
      async () => {
        now += 20_001;
      },
      20_000,
      () => now,
    );
    assert.equal(existsSync(join(run.dir, "closed.txt")), false, "a close slow enough that Chrome may have been killed");
  });
  await withRunAsync(async (run) => {
    await assert.rejects(
      closeAndMark(run, async () => {
        throw new Error("close failed");
      }),
      /close failed/,
    );
    assert.equal(existsSync(join(run.dir, "closed.txt")), false, "a close that threw");
  });
});

test("a Chrome that closed by itself before the run ended is never marked closed cleanly", async () => {
  // A stand-in for the run's Chrome: its "close" listeners, and whether close() was called.
  function standIn() {
    const listeners: (() => void)[] = [];
    const chrome = {
      closed: false,
      on(_event: "close", listener: () => void) {
        listeners.push(listener);
      },
      async close() {
        chrome.closed = true;
      },
      crash() {
        for (const listener of listeners) listener();
      },
    };
    return chrome;
  }
  await withRunAsync(async (run) => {
    const chrome = standIn();
    await closeAndMark(run, closerFor(chrome));
    assert.equal(chrome.closed, true, "closed by the run's end");
    assert.equal(existsSync(join(run.dir, "closed.txt")), true, "still open at the end: closed cleanly");
  });
  await withRunAsync(async (run) => {
    const chrome = standIn();
    const close = closerFor(chrome);
    chrome.crash();
    await assert.rejects(closeAndMark(run, close), /closed before the run ended/);
    assert.equal(chrome.closed, false, "nothing left to close");
    assert.equal(existsSync(join(run.dir, "closed.txt")), false, "gone mid-run: no mark, so the alarm");
  });
});

test("the run's end closes Chrome first and only then judges and removes the profile", async () => {
  await withAlarmFolderAsync(async (alarm, unchecked) => {
    const run = startRun([alarm, unchecked], unchecked);
    claimLaunch(run);
    const order: string[] = [];
    // Chrome writes its answer back as it closes: judged before the close,
    // the profile would still hold ours and raise the alarm.
    await endRun(
      run,
      async () => {
        order.push("close");
        assert.equal(existsSync(run.profile), true, "the profile is still there while Chrome closes");
        keep(run, { os_password_blank: false, os_password_last_changed: CHROME_WROTE });
      },
      alarm,
      unchecked,
    );
    assert.deepEqual(order, ["close"]);
    assert.equal(existsSync(run.dir), false, "removed after the close");
    assert.equal(existsSync(unchecked), false);
    assert.equal(existsSync(alarm), false);
  });
});

test("the run's end raises the alarm when Chrome's close fails or is missing, and still removes the profile", async () => {
  await withAlarmFolderAsync(async (alarm, unchecked) => {
    const run = startRun([alarm, unchecked], unchecked);
    claimLaunch(run);
    await assert.rejects(
      endRun(
        run,
        async () => {
          throw new Error("close failed");
        },
        alarm,
        unchecked,
      ),
      /ALARM: .*did not close cleanly/,
    );
    assert.equal(existsSync(run.dir), false);
    assert.equal(existsSync(unchecked), true);
    assert.equal(existsSync(alarm), true);
  });
  await withAlarmFolderAsync(async (alarm, unchecked) => {
    // Global setup failed while starting Chrome, so there is nothing to close.
    const run = startRun([alarm, unchecked], unchecked);
    claimLaunch(run);
    await assert.rejects(endRun(run, undefined, alarm, unchecked), /ALARM: .*did not close cleanly/);
    assert.equal(existsSync(run.dir), false);
  });
});

test("a run refused before Chrome started ends clean", async () => {
  await withAlarmFolderAsync(async (alarm, unchecked) => {
    const run = startRun([alarm, unchecked], unchecked);
    await endRun(run, undefined, alarm, unchecked);
    assert.equal(existsSync(run.dir), false);
    assert.equal(existsSync(unchecked), false);
    assert.equal(existsSync(alarm), false);
  });
});

/** Runs `body` with a temporary folder for alarm files, removed afterwards. */
async function withAlarmFolderAsync(body: (alarm: string, unchecked: string) => Promise<void>): Promise<void> {
  const dir = mkdtempSync(join(tmpdir(), "rgw-alarm-"));
  try {
    await body(join(dir, "CHROME-ALARM.txt"), join(dir, "CHROME-RUN-UNCHECKED.txt"));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  assert.equal(existsSync(dir), false);
}
