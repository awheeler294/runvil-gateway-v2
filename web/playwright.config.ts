// The browser tests (R-72): Playwright drives the installed Google Chrome
// (its `chrome` channel; no browser is ever downloaded, PLAN-MVP2.md
// section 3) against the built Gateway, started by each test in a temporary
// home. Nothing is recorded (no traces, screenshots or videos), so the tests
// write no files of their own.

import { defineConfig } from "@playwright/test";

import { checkSwitch, ignoredSpecs, realHfOn } from "./tests/harness/switch.ts";

// Switched OFF by the owner's order of 2026-11-19 (KNOWN-PROBLEMS.md): each
// start of Chrome with a fresh profile made a failed Windows sign-in and
// locked the account. This stops every way of running the browser tests
// (`npm test`, `node test.ts`, `npx playwright test`) before Chrome starts,
// unless the run was started by `node test.ts --owner-approved`: its
// one-run token in RGW_BROWSER_TESTS must be the one test.ts wrote into
// the mark file, and that test.ts must still run (tests/harness/switch.ts).
// A variable set or left in a window never counts. Only the owner turns
// them on. Even then UI mode, debug, headed and PWDEBUG are refused: they
// can open Playwright's own browser or inspector outside the guarded
// fixtures.
checkSwitch(process.argv, process.env);

export default defineConfig({
  testDir: "tests",
  testMatch: "**/*.spec.ts",
  // The one test against the real Hugging Face (tests/real-hf.spec.ts) is
  // left out unless the run was started with `node test.ts
  // --owner-approved --real-hf`, and then runs alone
  // (tests/harness/switch.ts).
  testIgnore: ignoredSpecs(realHfOn(process.env)),
  // Starts the run's ONE Chrome, once, in this runner's own process, and
  // returns the run's teardown: once every worker has stopped, it closes
  // Chrome and only then judges the run's Chrome profile; on any doubt it
  // writes web/CHROME-ALARM.txt (tests/harness/global-setup.ts,
  // tests/harness/chrome-profile.ts).
  globalSetup: "./tests/harness/global-setup.ts",
  // One test at a time: each starts its own Gateway, and the laptop also
  // runs the Rust suites (CLAUDE.md, "Working routine").
  workers: 1,
  fullyParallel: false,
  forbidOnly: true,
  retries: 0,
  // The run goes on past a failing test, so one run shows every problem
  // (the owner's standing order, 2026-11-21, KNOWN-PROBLEMS.md), still on
  // its ONE Chrome: Playwright starts a new worker after a failed test, and
  // the new worker only connects to the Chrome global setup started; no
  // worker starts Chrome, and a second start in a run is refused anyway.
  timeout: 90_000,
  reporter: "list",
  outputDir: "test-results",
  preserveOutput: "never",
  // Chrome itself is started once per run by global setup (startRunChrome in
  // tests/harness/fixtures.ts), headless, from the installed Google Chrome,
  // with service workers blocked, on the run's one profile, prepared so it
  // should never sign in to Windows (tests/harness/chrome-profile.ts), and
  // listening for the workers on 127.0.0.1 only; every test shares it
  // through the `chrome` fixture. Playwright's own `browser` is refused.
  use: {
    browserName: "chromium",
    trace: "off",
    screenshot: "off",
    video: "off",
  },
});
