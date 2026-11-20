// The browser tests' on switch (KNOWN-PROBLEMS.md, 2026-11-19). They are
// switched off: playwright.config.ts refuses to load unless RGW_BROWSER_TESTS
// is "owner-approved". The owner switches them on for one run only with
// `node test.ts --owner-approved …`: test.ts sets the variable in
// Playwright's own process and nowhere else, so nothing stays on in the
// owner's window, even after Ctrl+C. Even when switched on, the modes that
// open Playwright's own browser or inspector outside the guarded fixtures
// (UI mode, debug, headed, PWDEBUG) are refused.

/** The one-run argument test.ts takes. */
export const SWITCH_ARG = "--owner-approved";

/** The variable the config reads, set only in Playwright's own process. */
export const SWITCH_ENV = "RGW_BROWSER_TESTS";

/** An environment, as `process.env`. */
export type Env = Record<string, string | undefined>;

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
      arg === "-u",
  );
  if (env["PWDEBUG"] !== undefined) {
    refused.push("PWDEBUG");
  }
  return refused;
}

/** Playwright's arguments and environment for one run of `node test.ts <args>`. */
export function childRun(args: readonly string[], env: Env): { args: string[]; env: Env; refused: string[] } {
  const child: Env = { ...env };
  // A switch left in the window never counts; only this run's argument does.
  delete child[SWITCH_ENV];
  if (args.includes(SWITCH_ARG)) {
    child[SWITCH_ENV] = "owner-approved";
  }
  const rest = args.filter((arg) => arg !== SWITCH_ARG);
  return { args: rest, env: child, refused: refusedModes(rest, child) };
}

/** The config's check: throws unless switched on for this run, or if a refused mode is asked for. */
export function checkSwitch(argv: readonly string[], env: Env): void {
  if (env[SWITCH_ENV] !== "owner-approved") {
    throw new Error(
      "The browser tests are switched off: starting Chrome locked the Windows account (KNOWN-PROBLEMS.md, 2026-11-19). Only the owner turns them back on, for one run.",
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
// has a second switch on top of the one above, the real-model suite's own
// network switch (crates/gateway-conformance/README.md): it runs only when
// the window has RUNVIL_GATEWAY_TEST_NETWORK=1, and then it runs alone; in
// every other run it is left out. `browser-gateway --real-hf` refuses to
// start without the same switch.

/** The network switch, shared with the Rust real-model suite. */
export const NETWORK_ENV = "RUNVIL_GATEWAY_TEST_NETWORK";

/** The file of the one browser test that reaches the real Hugging Face. */
export const REAL_HF_SPEC = "real-hf.spec.ts";

/** Whether `env` switches on the real Hugging Face test. */
export function realHfOn(env: Env): boolean {
  return env[NETWORK_ENV] === "1";
}

/**
 * What Playwright leaves out (`testIgnore`, matched against each file's
 * full path): normally the real Hugging Face test; with the network switch,
 * every other test, so it runs alone.
 */
export function ignoredSpecs(env: Env): RegExp {
  const name = REAL_HF_SPEC.replaceAll(".", String.raw`\.`);
  const slash = String.raw`[\\/]`;
  return realHfOn(env) ? new RegExp(`^(?!.*${slash}${name}$)`) : new RegExp(`${slash}${name}$`);
}
