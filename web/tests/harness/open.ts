// Opening the page in either mode for a browser test (R-72): in a browser
// through the Settings URL, or inside the stand-in Workshop's panel. A test
// that runs in both modes gets a `Root` to find the page's elements in, and
// the page's own frame to read its address from.

import type { Frame, FrameLocator, Page } from "@playwright/test";

import { expect } from "./fixtures.ts";

import type { TestGateway } from "./gateway.ts";
import type { StandIn } from "./standin.ts";

/** Where a test finds the page's elements. */
export type Root = Page | FrameLocator;

/** The page, opened. */
export interface Opened {
  /** Its elements. */
  readonly root: Root;
  /** Its own frame (the top page in a browser, the iframe in the panel). */
  frame(): Frame;
  /** Errors the page logged or threw, such as a blocked inline script. */
  readonly errors: string[];
}

/**
 * Collects the page's console errors and uncaught exceptions. Chrome's
 * complaint about Workshop's own policy text (its `ws://[::1]:*` source,
 * copied as Workshop has it) is not the page's and is left out.
 */
function collectErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error" && !message.text().includes("contains an invalid source")) {
      errors.push(message.text());
    }
  });
  page.on("pageerror", (error) => errors.push(error.message));
  return errors;
}

/** Waits for the page in `root` to have started. */
async function ready(root: Root): Promise<void> {
  await expect(root.locator("html")).toHaveAttribute("data-ready", "true");
}

/** Opens the page in a browser, signed in through the Settings URL (S-20.2). */
export async function inBrowser(page: Page, gateway: TestGateway, hash = ""): Promise<Opened> {
  const errors = collectErrors(page);
  await page.goto(`${gateway.origin}/auth?key=${encodeURIComponent(gateway.apiKey)}`);
  if (hash !== "") {
    await page.goto(`${gateway.origin}/config/${hash}`);
  }
  await ready(page);
  return { root: page, frame: () => page.mainFrame(), errors };
}

/** Opens the page in the stand-in Workshop's panel (C-8.2). */
export async function inPanel(page: Page, standIn: StandIn): Promise<Opened> {
  const errors = collectErrors(page);
  await page.goto(`${standIn.origin}/`);
  const root = page.frameLocator("#panel");
  await ready(root);
  const frame = (): Frame => {
    const found = page.frames().find((one) => one.url().includes("/gateway/config/"));
    if (found === undefined) {
      throw new Error("the panel's frame is not there");
    }
    return found;
  };
  return { root, frame, errors };
}

/** Bytes in a GiB. */
const GIB = 1024 ** 3;

/** `bytes` as the pills show it (S-20.8). */
export function gib(bytes: number): string {
  const value = bytes / GIB;
  return `${value < 100 ? value.toFixed(1) : Math.round(value).toString()} GiB`;
}

/** The pills' values and units, in order. */
export async function pills(root: Root): Promise<{ values: string[]; units: string[] }> {
  return {
    values: await root.locator(".rv-pill-value").allTextContents(),
    units: await root.locator(".rv-pill-unit").allTextContents(),
  };
}

/** `GET /admin/system` with the key, from the test itself. */
export async function system(gateway: TestGateway): Promise<Record<string, unknown>> {
  const answer = await fetch(`${gateway.origin}/admin/system`, {
    headers: { authorization: `Bearer ${gateway.apiKey}` },
  });
  expect(answer.status).toBe(200);
  return (await answer.json()) as Record<string, unknown>;
}
