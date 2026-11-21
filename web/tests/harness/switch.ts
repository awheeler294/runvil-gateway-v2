// The browser tests' on switch (KNOWN-PROBLEMS.md, 2026-11-19). They are
// switched off: playwright.config.ts refuses to load unless this run was
// started by `node test.ts --owner-approved …`. test.ts makes a new random
// token for each run, writes it with its own process number into a mark
// file (`MARK_FILE`), and gives the token to Playwright's own process only
// (`RGW_BROWSER_TESTS`); the config counts the switch only when that token
// is the mark's and the test.ts that wrote it still runs. test.ts removes
// the mark when Playwright ends. So nothing stays on in the owner's window,
// even after Ctrl+C, and a variable set or left in a window never counts:
// `npx playwright test` refuses. Even when switched on, the modes that open
// Playwright's own browser or inspector outside the guarded fixtures (UI
// mode, debug, headed, PWDEBUG) are refused.

import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** The one-run argument test.ts takes. */
export const SWITCH_ARG = "--owner-approved";

/** The variable holding this run's token, set only in Playwright's own process. */
export const SWITCH_ENV = "RGW_BROWSER_TESTS";

/** The mark of the run under way: written by test.ts, removed when it ends. */
export const MARK_FILE = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
  "node_modules",
  ".cache",
  "rgw-browser-run.json",
);

/** An environment, as `process.env`. */
export type Env = Record<string, string | undefined>;

/** The mark of one run: its token, and the process number of its test.ts. */
export type Mark = { token: string; pid: number };

/** The mark in `file`, or `undefined` when there is none or it is not one. */
export function readMark(file: string = MARK_FILE): Mark | undefined {
  let value: unknown;
  try {
    value = JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return undefined;
  }
  if (typeof value !== "object" || value === null) {
    return undefined;
  }
  const { token, pid } = value as Record<string, unknown>;
  if (typeof token !== "string" || token === "" || typeof pid !== "number" || !Number.isInteger(pid)) {
    return undefined;
  }
  return { token, pid };
}

/** Writes `mark` into `file`, replacing an old one. */
export function writeMark(mark: Mark, file: string = MARK_FILE): void {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify(mark));
}

/** Removes the mark in `file`, if any. */
export function removeMark(file: string = MARK_FILE): void {
  rmSync(file, { force: true });
}

/** Whether the process numbered `pid` runs (signal 0 only asks). */
export function processAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return (error as { code?: unknown }).code === "EPERM";
  }
}

/** Whether `env` carries the token of `mark`, whose test.ts still runs. */
export function switchedOn(env: Env, mark: Mark | undefined, alive: (pid: number) => boolean): boolean {
  const token = env[SWITCH_ENV];
  return token !== undefined && token !== "" && mark !== undefined && mark.token === token && alive(mark.pid);
}

/** What in `argv` and `env` would open a browser or inspector outside the guard. */
export function refusedModes(argv: readonly string[], env: Env): string[] {
  const refused = argv.filter(
    (arg) =>
      arg === "--ui" ||
      arg.startsWith("--ui-") ||
      arg.startsWith("--ui=") ||
      arg === "--debug" ||
      arg.startsWith("--debug=") ||
      arg === "--headed" ||
      arg === "-u" ||
      // The run has one Chrome context, shared by one worker at a time.
      arg === "--workers" ||
      arg.startsWith("--workers=") ||
      arg.startsWith("-j"),
  );
  if (env["PWDEBUG"] !== undefined) {
    refused.push("PWDEBUG");
  }
  return refused;
}

/**
 * Playwright's arguments and environment for one run of `node test.ts
 * <args>` whose token is `token`. Switches left in the window never count:
 * they are taken out, and only this run's arguments put them back.
 */
export function childRun(
  args: readonly string[],
  env: Env,
  token: string,
): { args: string[]; env: Env; refused: string[] } {
  const child: Env = { ...env };
  delete child[SWITCH_ENV];
  delete child[REAL_HF_ENV];
  delete child[NETWORK_ENV];
  if (args.includes(SWITCH_ARG)) {
    child[SWITCH_ENV] = token;
    if (args.includes(REAL_HF_ARG)) {
      child[REAL_HF_ENV] = token;
      // For `browser-gateway --real-hf`, in this run only.
      child[NETWORK_ENV] = "1";
    }
  }
  const rest = args.filter((arg) => arg !== SWITCH_ARG && arg !== REAL_HF_ARG);
  return { args: rest, env: child, refused: refusedModes(rest, child) };
}

/**
 * The config's check: throws unless switched on for this run (`mark`, by
 * default the mark file's, and `alive`), or if a refused mode is asked for.
 */
export function checkSwitch(
  argv: readonly string[],
  env: Env,
  mark: Mark | undefined = readMark(),
  alive: (pid: number) => boolean = processAlive,
): void {
  if (!switchedOn(env, mark, alive)) {
    throw new Error(
      "The browser tests are switched off: starting Chrome locked the Windows account (KNOWN-PROBLEMS.md, 2026-11-19). Only the owner turns them back on, for one run, with `node test.ts --owner-approved`; `npx playwright test` and a switch left in a window never count.",
    );
  }
  const refused = refusedModes(argv, env);
  if (refused.length > 0) {
    throw new Error(
      `The browser tests refuse ${refused.join(", ")}: it can open Playwright's own browser or inspector outside the guarded fixtures (KNOWN-PROBLEMS.md).`,
    );
  }
}

// The one browser test against the real Hugging Face (PLAN-MVP2.md,
// milestone 7.2: one small download into the test's own temporary folder)
// has a second switch on top of the one above: test.ts's own argument
// `--real-hf`, for that one run, which puts this run's token in
// `RGW_BROWSER_TESTS_REAL_HF`. Then it runs alone; in every other run it is
// left out. A RUNVIL_GATEWAY_TEST_NETWORK left in the window changes
// nothing: test.ts takes it out, and sets it to 1 in Playwright's process
// only for the `--real-hf` run, because `browser-gateway --real-hf` refuses
// to start without it.

/** The second one-run argument test.ts takes. */
export const REAL_HF_ARG = "--real-hf";

/** The variable holding this run's token when the real Hugging Face test runs. */
export const REAL_HF_ENV = "RGW_BROWSER_TESTS_REAL_HF";

/** The network switch, shared with the Rust real-model suite. */
export const NETWORK_ENV = "RUNVIL_GATEWAY_TEST_NETWORK";

/** The file of the one browser test that reaches the real Hugging Face. */
export const REAL_HF_SPEC = "real-hf.spec.ts";

/** Whether this run (`env`, `mark`, `alive`) switches on the real Hugging Face test. */
export function realHfOn(
  env: Env,
  mark: Mark | undefined = readMark(),
  alive: (pid: number) => boolean = processAlive,
): boolean {
  return switchedOn(env, mark, alive) && env[REAL_HF_ENV] === mark?.token;
}

/**
 * What Playwright leaves out (`testIgnore`, matched against each file's
 * full path): normally the real Hugging Face test; when `realHf`, every
 * other test, so it runs alone.
 */
export function ignoredSpecs(realHf: boolean): RegExp {
  const name = REAL_HF_SPEC.replaceAll(".", String.raw`\.`);
  const slash = String.raw`[\\/]`;
  return realHf ? new RegExp(`^(?!.*${slash}${name}$)`) : new RegExp(`${slash}${name}$`);
}
