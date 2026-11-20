// The browser tests (R-72): Playwright drives the installed Google Chrome
// (its `chrome` channel; no browser is ever downloaded, PLAN-MVP2.md
// section 3) against the built Gateway, started by each test in a temporary
// home. Nothing is recorded (no traces, screenshots or videos), so the tests
// write no files of their own.

import { defineConfig } from "@playwright/test";

import { checkSwitch, ignoredSpecs } from "./tests/harness/switch.ts";

// Switched OFF by the owner's order of 2026-11-19 (KNOWN-PROBLEMS.md): each
// start of Chrome with a fresh profile made a failed Windows sign-in and
// locked the account. This stops every way of running the browser tests
// (`npm test`, `node test.ts`, `npx playwright test`) before Chrome starts,
// unless RGW_BROWSER_TESTS is "owner-approved", meant to be set only by
// `node test.ts --owner-approved`, in Playwright's own process, for
// that one run (tests/harness/switch.ts). Only the owner turns them on.
// Even then UI mode, debug, headed and PWDEBUG are refused: they can open
// Playwright's own browser or inspector outside the guarded fixtures.
checkSwitch(process.argv, process.env);

export default defineConfig({
  testDir: "tests",
  testMatch: "**/*.spec.ts",
  // The one test against the real Hugging Face (tests/real-hf.spec.ts) is
  // left out unless RUNVIL_GATEWAY_TEST_NETWORK=1, and then runs alone
  // (tests/harness/switch.ts).
  testIgnore: ignoredSpecs(process.env),
  globalSetup: "./tests/harness/global-setup.ts",
  // Judges the run's one Chrome profile after Chrome closed; on any doubt it
  // writes web/CHROME-ALARM.txt (tests/harness/chrome-profile.ts).
  globalTeardown: "./tests/harness/global-teardown.ts",
  // One test at a time: each starts its own Gateway, and the laptop also
  // runs the Rust suites (CLAUDE.md, "Working routine").
  workers: 1,
  fullyParallel: false,
  forbidOnly: true,
  retries: 0,
  // ONE Chrome per run: after a failed test Playwright would start a new
  // worker, and with it a second Chrome, so the run stops at the first
  // failure (and the fixtures refuse a second start anyway).
  maxFailures: 1,
  timeout: 90_000,
  reporter: "list",
  outputDir: "test-results",
  preserveOutput: "never",
  // Chrome itself is started once per run by the `chrome` fixture (tests/
  // harness/fixtures.ts), headless, from the installed Google Chrome, with
  // service workers blocked, on the run's one profile, prepared so it should
  // never sign in to Windows (tests/harness/chrome-profile.ts); every test
  // shares it. Playwright's own `browser` is refused.
  use: {
    browserName: "chromium",
    trace: "off",
    screenshot: "off",
    video: "off",
  },
});
