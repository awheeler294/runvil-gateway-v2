// The browser tests (R-72): Playwright drives the installed Google Chrome
// (its `chrome` channel; no browser is ever downloaded, PLAN-MVP2.md
// section 3) against the built Gateway, started by each test in a temporary
// home. Nothing is recorded (no traces, screenshots or videos), so the tests
// write no files of their own.

import { defineConfig } from "@playwright/test";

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
  use: {
    browserName: "chromium",
    channel: "chrome",
    headless: true,
    trace: "off",
    screenshot: "off",
    video: "off",
    serviceWorkers: "block",
  },
});
