// The browser-test run's one Chrome, on one profile prepared so that Chrome
// should never sign in to Windows (CLAUDE.md, "Tests"; KNOWN-PROBLEMS.md,
// 2026-11-19), and the alarm that stops every later run on any doubt.
//
// Chrome on Windows checks whether the Windows password is blank by signing
// in with an empty password, which Windows counts as a failed sign-in.
// Chromium 157 and 158 (password_manager_util_win.cc,
// CheckBlankPasswordWithPrefs) skip that sign-in when the profile's kept
// `os_password_last_changed` is above zero and not earlier than the
// password's last change. Global setup makes one profile per run with the
// latest possible time kept, and the run starts Chrome on it once.
//
// What the alarm can and cannot see. Whenever Chrome runs that check it
// writes the kept time back as the password's last change plus one second,
// WHETHER OR NOT it signed in, and it keeps "not blank" either way on this
// account. So `Local State` cannot prove a failed sign-in, nor rule one out:
// only Windows' Security log can (Event 4625), and this account cannot read
// it without an administrator, so only the owner's look at that log proves
// a run made no failed sign-in. The alarm therefore trips on every sign of
// doubt: Chrome cut off before closing cleanly (or closing too slowly),
// `Local State` missing or unreadable, a Chrome that ran but left our answer
// unchanged (it writes its own back whenever it checks, so ours means it was
// killed before saving), any answer other than what a skipped check writes,
// a changed answer without Chrome, a profile that cannot be removed, or a
// run that never got as far as these checks (its "unchecked" mark stays).
// Chrome's exit code is not visible through Playwright's persistent context.

import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** The latest time Chrome can keep (the largest 64-bit number), as Chrome writes it: a string. */
export const KEPT_LAST_CHANGE = "9223372036854775807";

/** The largest 64-bit number. */
const INT64_MAX = 9223372036854775807n;

/** Microseconds between 1601-01-01 (Chrome's zero on Windows) and 1970-01-01. */
const EPOCH_1601_MICROS = 11644473600000000n;

/** How much later than Chrome's close a skipped check's time may be: its one second, and one for the clock. */
const SKEW_MICROS = 2_000_000n;

/** The alarm file: while it exists, no browser test starts Chrome. */
export const ALARM_FILE = join(import.meta.dirname, "..", "..", "CHROME-ALARM.txt");

/** A run's "unchecked" mark: there from global setup until its checks pass, so a run cut off stops the next. */
export const UNCHECKED_FILE = join(import.meta.dirname, "..", "..", "CHROME-RUN-UNCHECKED.txt");

/** One run's folder and its Chrome profile inside it. */
export interface ChromeRun {
  /** The run's temporary folder: the profile, and the marks of Chrome's start and close. */
  readonly dir: string;
  /** Chrome's profile folder (its user data directory). */
  readonly profile: string;
}

/** The `Local State` written into the run's profile. */
export function preparedLocalState(): Record<string, unknown> {
  return {
    password_manager: {
      os_password_blank: false,
      os_password_last_changed: KEPT_LAST_CHANGE,
    },
  };
}

/** The run in the folder `dir`. */
export function runAt(dir: string): ChromeRun {
  return { dir, profile: join(dir, "profile") };
}

/** Makes a new temporary run folder whose profile has the answer already kept. */
export function makeRun(): ChromeRun {
  const run = runAt(mkdtempSync(join(tmpdir(), "rgw-chrome-")));
  mkdirSync(run.profile);
  writeFileSync(join(run.profile, "Local State"), JSON.stringify(preparedLocalState()));
  return run;
}

/** Removes a run folder, retrying while Windows still holds its files. */
export function removeRun(run: ChromeRun): void {
  rmSync(run.dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
  if (existsSync(run.dir)) {
    throw new Error(`Chrome's test run folder ${run.dir} could not be removed`);
  }
}

/** `date` as Chrome keeps times on Windows: microseconds since 1601-01-01 UTC. */
export function windowsMicros(date: Date): bigint {
  return BigInt(date.getTime()) * 1000n + EPOCH_1601_MICROS;
}

/** Marks that Chrome is about to start; refuses a second start in the same run. */
export function claimLaunch(run: ChromeRun, now: Date = new Date()): void {
  try {
    writeFileSync(join(run.dir, "launched.txt"), now.toISOString(), { flag: "wx" });
  } catch (error) {
    throw new Error(`Chrome was already started once in this run (${run.dir}); a run starts it only once: ${String(error)}`);
  }
}

/** Marks that Chrome closed cleanly at `now`. */
export function markClosed(run: ChromeRun, now: Date = new Date()): void {
  writeFileSync(join(run.dir, "closed.txt"), windowsMicros(now).toString());
}

/** Why the kept time `value` is neither ours nor what a skipped check writes, or `undefined`. */
function oddTime(value: unknown, launched: boolean, closed: bigint | undefined): string | undefined {
  if (value === KEPT_LAST_CHANGE) {
    // Chrome ran the check within seconds of starting on 2026-11-19 and
    // writes its answer back every time it does; ours still there means it
    // was cut off before saving, or did something we cannot explain.
    return launched ? "Chrome started and closed but never wrote its answer back (killed before saving?)" : undefined;
  }
  if (!launched || closed === undefined) {
    return "it changed although Chrome never started";
  }
  if (typeof value !== "string" || !/^[1-9][0-9]{0,18}$/.test(value)) {
    return "it is not a time Chrome writes";
  }
  const time = BigInt(value);
  if (time > INT64_MAX || time > closed + SKEW_MICROS) {
    return "it is later than Chrome's close";
  }
  return undefined;
}

/**
 * Why the finished run `run` leaves doubt that Chrome made a failed Windows
 * sign-in, or `undefined` when everything is as the source says a run that
 * skipped the sign-in leaves it (which still does not prove it: see above).
 */
export function judgeRun(run: ChromeRun): string | undefined {
  const launched = existsSync(join(run.dir, "launched.txt"));
  const closedFile = join(run.dir, "closed.txt");
  let closed: bigint | undefined;
  if (existsSync(closedFile)) {
    const text = (() => {
      try {
        return readFileSync(closedFile, "utf8");
      } catch {
        return "";
      }
    })();
    if (!/^[0-9]+$/.test(text)) {
      return `cannot read when Chrome closed (${closedFile})`;
    }
    closed = BigInt(text);
    if (!launched) {
      return "Chrome closed but was never started: the run's marks make no sense";
    }
  } else if (launched) {
    return "Chrome started but did not close cleanly (cut off, killed or crashed), so it may have signed in to Windows without saving";
  }
  const path = join(run.profile, "Local State");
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
  const odd = blank !== false ? "it does not say \"not blank\"" : oddTime(lastChange, launched, closed);
  if (odd !== undefined) {
    return `Chrome's kept answer is not ours or a skipped check's (os_password_blank ${JSON.stringify(blank)}, os_password_last_changed ${JSON.stringify(lastChange)}: ${odd}): it may have signed in to Windows`;
  }
  return undefined;
}

/** Throws if any of the alarm files `files` exists. */
export function refuseIfAlarm(files: readonly string[] = [ALARM_FILE, UNCHECKED_FILE]): void {
  for (const file of files) {
    if (existsSync(file)) {
      throw new Error(
        `Browser tests stopped: ${file} exists, so Chrome may have made a failed Windows sign-in. ` +
          "Tell the owner; only the owner decides when to delete it.",
      );
    }
  }
}

/** Writes the alarm file at `alarm` with `reason`, and throws. */
export function raiseAlarm(reason: string, alarm: string = ALARM_FILE): never {
  writeFileSync(
    alarm,
    `${new Date().toISOString()}\n${reason}\n\n` +
      "Every browser test refuses to start Chrome while this file exists " +
      "(KNOWN-PROBLEMS.md, 2026-11-19). Only Windows' Security log (Event 4625) " +
      "shows whether a sign-in failed. Tell the owner before deleting it.\n",
  );
  throw new Error(`ALARM: ${reason}. All browser tests are stopped (${alarm}).`);
}

/** Global setup's part: refuses on any alarm, then makes the run and marks it unchecked. */
export function startRun(
  alarms: readonly string[] = [ALARM_FILE, UNCHECKED_FILE],
  unchecked: string = UNCHECKED_FILE,
): ChromeRun {
  refuseIfAlarm(alarms);
  const run = makeRun();
  writeFileSync(
    unchecked,
    `${new Date().toISOString()}\nA browser-test run started (${run.dir}) and has not finished its Chrome checks.\n` +
      "If this file is still here after the run, the run was cut off: tell the owner.\n",
  );
  return run;
}

/** Global teardown's part: judges the run, removes it, and raises the alarm on any doubt. */
export function finishRun(run: ChromeRun, alarm: string = ALARM_FILE, unchecked: string = UNCHECKED_FILE): void {
  const problem = judgeRun(run);
  let removal: string | undefined;
  try {
    removeRun(run);
  } catch (error) {
    removal = `${String(error)}: Chrome may still be running`;
  }
  const reason = problem ?? removal;
  if (reason !== undefined) {
    raiseAlarm(reason, alarm);
  }
  rmSync(unchecked, { force: true });
}
