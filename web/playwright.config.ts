// The browser tests (R-72): Playwright drives the installed Google Chrome
// (its `chrome` channel; no browser is ever downloaded, PLAN-MVP2.md
// section 3) against the built Gateway, started by each test in a temporary
// home. Nothing is recorded (no traces, screenshots or videos), so the tests
// write no files of their own.

import { defineConfig } from "@playwright/test";

// Switched OFF by the owner's order of 2026-11-19 (KNOWN-PROBLEMS.md): each
// start of Chrome with a fresh profile made a failed Windows sign-in and
// locked the account. This stops every way of running the browser tests
// (`npm test`, `node test.ts`, `npx playwright test`) before Chrome starts,
// unless RGW_BROWSER_TESTS is "owner-approved": set it only for a run the
// owner has approved, that one run. Only the owner turns them back on.
if (process.env["RGW_BROWSER_TESTS"] !== "owner-approved") {
  throw new Error(
    "The browser tests are switched off: starting Chrome locked the Windows account (KNOWN-PROBLEMS.md, 2026-11-19). Only the owner turns them back on.",
  );
}

export default defineConfig({
  testDir: "tests",
  testMatch: "**/*.spec.ts",
  globalSetup: "./tests/harness/global-setup.ts",
  // One test at a time: each starts its own Gateway, and the laptop also
  // runs the Rust suites (CLAUDE.md, "Working routine").
  workers: 1,
  fullyParallel: false,
  forbidOnly: true,
  retries: 0,
  timeout: 90_000,
  reporter: "list",
  outputDir: "test-results",
  preserveOutput: "never",
  // Chrome itself is started by the `context` fixture (tests/harness/
  // fixtures.ts), headless, from the installed Google Chrome, with service
  // workers blocked, on a profile prepared so it never signs in to Windows
  // (tests/harness/chrome-profile.ts). Playwright's own `browser` is refused.
  use: {
    browserName: "chromium",
    trace: "off",
    screenshot: "off",
    video: "off",
  },
});
