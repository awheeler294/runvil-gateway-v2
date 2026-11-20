// Chrome's profile for each browser test, prepared so that Chrome never
// signs in to Windows (CLAUDE.md, "Tests"; KNOWN-PROBLEMS.md, 2026-11-19).
//
// At start-up Chrome on Windows checks whether the Windows password is blank
// by signing in with an empty password, which Windows counts as a failed
// sign-in. Chrome keeps the answer in the profile's `Local State` file and
// skips the check while the kept time of the password's last change is not
// older than the real one (Chromium's `CheckBlankPasswordWithPrefs`). Every
// test gets a new temporary profile with the answer already kept: "not
// blank", checked at the latest possible time, so Chrome never asks.
//
// The alarm: after Chrome closes, the kept answer must be exactly as written.
// If Chrome asked Windows anyway it writes the real time back, so the test
// fails and an alarm file stops every later browser test before Chrome
// starts, until someone deletes the file by hand.

import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** The latest time Chrome can keep (the largest 64-bit number), as Chrome writes it: a string. */
export const KEPT_LAST_CHANGE = "9223372036854775807";

/** The `Local State` written into each new profile. */
export function preparedLocalState(): Record<string, unknown> {
  return {
    password_manager: {
      os_password_blank: false,
      os_password_last_changed: KEPT_LAST_CHANGE,
    },
  };
}

/** Makes a new temporary profile folder with the answer already kept. */
export function makeProfile(): string {
  const dir = mkdtempSync(join(tmpdir(), "rgw-chrome-"));
  writeFileSync(join(dir, "Local State"), JSON.stringify(preparedLocalState()));
  return dir;
}

/** Removes a profile folder, retrying while Windows still holds its files. */
export function removeProfile(dir: string): void {
  rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
  if (existsSync(dir)) {
    throw new Error(`Chrome's test profile ${dir} could not be removed`);
  }
}

/**
 * Why the profile in `dir` shows Chrome may have asked Windows, or
 * `undefined` when its kept answer is exactly as written.
 */
export function checkProfile(dir: string): string | undefined {
  const path = join(dir, "Local State");
  let state: unknown;
  try {
    state = JSON.parse(readFileSync(path, "utf8"));
  } catch (error) {
    return `cannot read ${path}: ${String(error)}`;
  }
  const kept =
    typeof state === "object" && state !== null ? (state as Record<string, unknown>)["password_manager"] : undefined;
  const fields = typeof kept === "object" && kept !== null ? (kept as Record<string, unknown>) : {};
  const blank = fields["os_password_blank"];
  const lastChange = fields["os_password_last_changed"];
  if (blank !== false || lastChange !== KEPT_LAST_CHANGE) {
    return `Chrome changed its kept answer (os_password_blank ${JSON.stringify(blank)}, os_password_last_changed ${JSON.stringify(lastChange)}): it may have signed in to Windows`;
  }
  return undefined;
}

/** The alarm file: while it exists, no browser test starts Chrome. */
export const ALARM_FILE = join(import.meta.dirname, "..", "..", "CHROME-ALARM.txt");

/** Throws if the alarm file at `alarm` exists. */
export function refuseIfAlarm(alarm: string = ALARM_FILE): void {
  if (existsSync(alarm)) {
    throw new Error(
      `Browser tests stopped: ${alarm} exists, so Chrome may have made a failed Windows sign-in. ` +
        "Tell the owner; only the owner decides when to delete it.",
    );
  }
}

/** Writes the alarm file at `alarm` with `reason`, and throws. */
export function raiseAlarm(reason: string, alarm: string = ALARM_FILE): never {
  writeFileSync(
    alarm,
    `${new Date().toISOString()}\n${reason}\n\n` +
      "Every browser test refuses to start Chrome while this file exists " +
      "(KNOWN-PROBLEMS.md, 2026-11-19). Tell the owner before deleting it.\n",
  );
  throw new Error(`ALARM: ${reason}. All browser tests are stopped (${alarm}).`);
}
