// The browser-test harness's own checks (milestone 4.2): the run's one
// Chrome starts through Playwright on the prepared profile, a Gateway
// starts in a temporary home and answers, the stand-in Workshop speaks the
// bridge, the network guard catches other hosts, and everything is cleaned
// up (the fixtures check the folder is gone). Whether Chrome kept its
// answer is judged once, after it closes, by the run's teardown
// (chrome-profile.ts); nothing a test reads while Chrome runs can show it.
// The page itself is served from milestone 4.3.

import { spawn } from "node:child_process";
import { existsSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, relative } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import type { Page } from "@playwright/test";

import { HEADLESS_CHROME, foreignProblem } from "./harness/checks.ts";
import { expect, test } from "./harness/fixtures.ts";
import { inBrowser } from "./harness/open.ts";

/** Posts `message` to the page's own window and waits for a reply of `type`. */
async function bridgeCall(
  page: Page,
  message: Record<string, unknown>,
  type: string,
): Promise<Record<string, unknown>> {
  return page.evaluate(
    ([sent, wanted]) =>
      new Promise<Record<string, unknown>>((done) => {
        const listener = (event: MessageEvent): void => {
          const data = event.data as Record<string, unknown> | null;
          if (data !== null && typeof data === "object" && data["type"] === wanted) {
            window.removeEventListener("message", listener);
            done(data);
          }
        };
        window.addEventListener("message", listener);
        window.postMessage(sent, window.location.origin);
      }),
    [message, type] as const,
  );
}

test("harness_starts_chrome_and_a_gateway_in_a_temporary_home", async ({ chromeProfile, page, gateway }) => {
  expect(await page.evaluate(() => navigator.userAgent)).toMatch(HEADLESS_CHROME);
  const profile = relative(realpathSync.native(tmpdir()), realpathSync.native(chromeProfile));
  expect(profile.startsWith("..") || profile === "", `${chromeProfile} is in the temporary folder`).toBe(false);
  const inside = relative(realpathSync.native(tmpdir()), realpathSync.native(gateway.root));
  expect(inside.startsWith("..") || inside === "", `${gateway.root} is in the temporary folder`).toBe(false);

  const answer = await page.goto(`${gateway.origin}/health`);
  expect(answer?.status()).toBe(200);
  // S-4.15 (milestone 19.11): `models`, `hf_relay` and `version` sit beside `status`.
  expect(await answer?.json()).toMatchObject({ status: "ok", models: [] });

  // The page has the settings Chrome was started with, although this test
  // reaches Chrome through its worker's connection (fixtures.ts, 2026-11-21).
  const settings = await page.evaluate(() => ({
    width: window.innerWidth,
    height: window.innerHeight,
    language: navigator.language,
    light: window.matchMedia("(prefers-color-scheme: light)").matches,
  }));
  expect(settings).toEqual({ width: 1280, height: 720, language: "en-US", light: true });
});

// What Chrome reports for HTML parsed only in an inert document (DOMParser,
// as DOMPurify does) on a page whose policy refuses inline script: run 6
// (2026-11-21, KNOWN-PROBLEMS.md) saw three "inline event handler" reports
// while a hostile model card was cleaned, though nothing ran. This records
// whether parsing alone, in a document that can run nothing, makes them.
test("harness_chrome_reports_the_policy_for_handlers_parsed_in_an_inert_document", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const policy = (): string[] => opened.errors.filter((error) => /Content Security Policy|Refused to/i.test(error));
  const before = policy().length;
  const ran = await page.evaluate(async () => {
    const parsed = new DOMParser().parseFromString(
      '<img src="x" onerror="window.rvInertRan = 1"><p onclick="window.rvInertRan = 1">p</p><svg onload="window.rvInertRan = 1"></svg>',
      "text/html",
    );
    await new Promise((done) => setTimeout(done, 500));
    return { ran: (window as unknown as Record<string, unknown>)["rvInertRan"] ?? null, nodes: parsed.body.childElementCount };
  });
  await page.waitForTimeout(500);
  expect(ran, "nothing ran in the inert document").toEqual({ ran: null, nodes: 3 });
  console.log(`inert-document policy reports: ${policy().length - before}`);
  expect(policy().length - before, "Chrome reports one per handler parsed, though none can run").toBe(3);
});

test("harness_stand_in_workshop_speaks_the_bridge_and_adds_the_key", async ({ page, gateway, standIn }) => {
  await page.goto(`${standIn.origin}/`);
  const frame = page.locator("#panel");
  await expect(frame).toHaveAttribute(
    "src",
    `/gateway/config/?mode=panel&bridge=${encodeURIComponent(standIn.origin)}`,
  );

  const context = await bridgeCall(page, { type: "rv-bridge-ready" }, "rv-context");
  expect(context).toEqual({ type: "rv-context", theme: "dark", route: "#/local" });

  const direct = await fetch(`${gateway.origin}/admin/status`);
  expect(direct.status, "the Gateway refuses the call without the key").toBe(401);
  const status = await bridgeCall(
    page,
    { type: "rv-api", id: "1", method: "GET", path: "/admin/status", body: null },
    "rv-api-result",
  );
  expect(status["id"]).toBe("1");
  expect(status["status"]).toBe(200);
  expect(String(status["contentType"])).toContain("application/json");

  const progress = await bridgeCall(
    page,
    { type: "rv-api", id: "2", method: "GET", path: "/admin/progress", body: null },
    "rv-api-result",
  );
  expect(progress["status"], "Workshop never forwards the progress stream").toBe(403);

  await page.evaluate(() => window.postMessage({ type: "rv-action", action: "apply" }, window.location.origin));
  await expect.poll(() => page.evaluate(() => Reflect.get(window, "rvStandInActions") as string[])).toEqual(["apply"]);
});

test("harness_blocks_and_reports_requests_to_other_hosts", async ({ page, gateway, network }) => {
  await page.goto(`${gateway.origin}/health`);
  const outside = "http://192.0.2.1/outside";
  await page.evaluate((url) => fetch(url).then(() => "reached", () => "blocked"), outside);
  expect(network.foreign).toEqual([outside]);
  // Cleared, so the guard's own check at the end of this test passes.
  network.foreign.length = 0;
});

test("harness_the_guards_end_check_fails_a_test_whose_page_reached_another_host", async ({ page, gateway, network }) => {
  // The very check the network fixture makes at the end of every test
  // (fixtures.ts), asked directly: an expected failure (test.fail) would
  // pass whatever made the test fail, a Chrome alarm included.
  await page.goto(`${gateway.origin}/health`);
  expect(foreignProblem(network.foreign), "nothing foreign yet").toBeUndefined();
  const outside = "http://192.0.2.1/outside";
  await page.evaluate((url) => fetch(url).then(() => "reached", () => "blocked"), outside);
  expect(foreignProblem(network.foreign)).toBe(`requests to hosts other than the Gateway and the stand-in: ${outside}`);
  // Cleared, so the guard's own check at the end of this test passes.
  network.foreign.length = 0;
});

/** Whether the process `pid` is running. */
function running(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

test("harness_an_interrupted_test_runner_leaves_no_gateway_or_folder", async () => {
  const script = join(dirname(fileURLToPath(import.meta.url)), "harness", "start-and-hang.ts");
  const runner = spawn(process.execPath, [script], { stdio: ["ignore", "pipe", "inherit"], windowsHide: true });
  const exited = new Promise((done) => runner.once("exit", done));
  const line = await new Promise<string>((done, fail) => {
    createInterface({ input: runner.stdout }).once("line", done);
    runner.once("exit", () => fail(new Error("the runner exited before its Gateway was live")));
  });
  const { pid, root } = JSON.parse(line) as { pid: number; root: string };
  expect(running(pid)).toBe(true);
  // Ended outright, as an interrupted test runner is, with no clean-up of its own.
  runner.kill();
  await exited;
  try {
    await expect.poll(() => running(pid), { timeout: 30_000, message: "the Gateway is still running" }).toBe(false);
    await expect.poll(() => existsSync(root), { timeout: 30_000, message: `${root} is still there` }).toBe(false);
  } finally {
    // Only when the check above failed: stop what this test started, by pid,
    // and remove its own test folder.
    if (running(pid)) {
      process.kill(pid);
    }
    if (existsSync(root) && basename(root).startsWith("rgw-")) {
      const inside = relative(realpathSync.native(tmpdir()), realpathSync.native(root));
      expect(inside.startsWith(".."), `${root} is in the temporary folder`).toBe(false);
      rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    }
  }
});
