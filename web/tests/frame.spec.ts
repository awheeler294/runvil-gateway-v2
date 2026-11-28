// The frame in both modes (R-72): the title bar with the Runvil icon, the
// product's name, the screen's name and the four hardware pills; the rail
// built from the screens that signed up, in the menu's order (Local, Remote,
// Profiles, Logs, API and Settings, decisions 479, 533 and 538); the screens'
// addresses (S-20.7, S-20.8, C-8.1).

import type { Page } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, gib, inBrowser, inPanel, pills, system } from "./harness/open.ts";
import type { TestGateway } from "./harness/gateway.ts";

/** A number at `path` of `value`, or `undefined`. */
function number(value: unknown, ...path: string[]): number | undefined {
  let at = value;
  for (const key of path) {
    at = at !== null && typeof at === "object" ? (at as Record<string, unknown>)[key] : undefined;
  }
  return typeof at === "number" ? at : undefined;
}

/** Checks the frame: title bar, rail, the Local screen and the pills. */
async function checkFrame(opened: Opened, gateway: TestGateway): Promise<void> {
  const { root } = opened;
  const mark = root.locator(".rv-titlebar img.rv-mark");
  await expect(mark).toHaveAttribute("src", "icons/runvil-icon.png");
  await expect.poll(() => mark.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  await expect(root.locator(".rv-product")).toHaveText("Runvil Gateway");
  await expect(root.locator(".rv-screen-name")).toHaveText("Local");
  expect(new URL(opened.frame().url()).hash).toBe("#/local");

  // The rail: only what signed up, in the menu's order: Local, Remote,
  // Profiles, Logs, API and Settings (decisions 281, 479, 533 and 538); it
  // widens and narrows.
  const items = root.locator(".rv-rail-item");
  await expect(items).toHaveCount(6);
  await expect(items.first()).toHaveAttribute("href", "#/local");
  await expect(items.first()).toHaveAttribute("aria-current", "page");
  await expect(items.locator(".rv-rail-label")).toHaveText(["Local", "Remote", "Profiles", "Logs", "API", "Settings"]);
  await expect(items.locator(".rv-rail-icon")).toHaveText(["▦", "☁", "☺", "☰", "{}", "⚙"]);
  await expect(items.nth(1)).toHaveAttribute("href", "#/remote");
  await expect(items.nth(1)).not.toHaveAttribute("aria-current", "page");
  await expect(items.nth(2)).toHaveAttribute("href", "#/profiles");
  await expect(items.nth(2)).not.toHaveAttribute("aria-current", "page");
  await expect(items.nth(3)).toHaveAttribute("href", "#/logs");
  await expect(items.nth(3)).not.toHaveAttribute("aria-current", "page");
  await expect(items.nth(4)).toHaveAttribute("href", "#/api");
  await expect(items.nth(4)).not.toHaveAttribute("aria-current", "page");
  await expect(items.nth(5)).toHaveAttribute("href", "#/settings");
  await expect(items.nth(5)).not.toHaveAttribute("aria-current", "page");
  const rail = root.locator(".rv-rail");
  const toggle = root.locator(".rv-rail-toggle");
  await expect(toggle).toHaveText("›");
  expect(await rail.evaluate((nav) => nav.getBoundingClientRect().width)).toBe(56);
  await toggle.click();
  await expect(toggle).toHaveText("‹");
  await expect.poll(() => rail.evaluate((nav) => nav.getBoundingClientRect().width)).toBe(150);
  await toggle.click();
  await expect.poll(() => rail.evaluate((nav) => nav.getBoundingClientRect().width)).toBe(56);

  // The Local screen: its list is empty, with no sample models.
  await expect(root.locator(".rv-local-rows li")).toHaveCount(0);

  // The pills, from GET /admin/system: no model server, so no card.
  const height = await root.locator(".rv-titlebar").evaluate((bar) => bar.getBoundingClientRect().height);
  expect(height).toBeGreaterThanOrEqual(56);
  expect(height).toBeLessThanOrEqual(60);
  const known = await system(gateway);
  await expect.poll(async () => (await pills(root)).values[1]).not.toBe("…");
  const shown = await pills(root);
  expect(shown.units).toEqual(["VRAM", "RAM", "free", "CPU"]);
  expect(shown.values[0]).toBe("—");
  expect(shown.values[1]).toBe(gib(number(known, "ram", "total_bytes") ?? -1));
  const free = number(known, "disk", "free_gb") ?? -1;
  const disk = shown.values[2] ?? "";
  expect(disk).toMatch(/^\d+(\.\d)? GiB$/);
  expect(Math.abs(Number.parseFloat(disk) - (free * 1e9) / 1024 ** 3)).toBeLessThan(1);
  expect(shown.values[3]).toBe(`${number(known, "cpu", "physical_cores")}/${number(known, "cpu", "logical_cores")}`);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(opened.errors, "no errors, and nothing the page's policy blocked").toEqual([]);
}

test("s20_7_s20_8_c8_1_the_frame_shows_the_title_bar_rail_and_hardware_pills_in_a_browser", async ({
  page,
  gateway,
}) => {
  await checkFrame(await inBrowser(page, gateway), gateway);
});

test("s20_7_s20_8_c8_1_the_frame_shows_the_title_bar_rail_and_hardware_pills_in_workshops_panel", async ({
  page,
  gateway,
  standIn,
}) => {
  await checkFrame(await inPanel(page, standIn), gateway);
});

test("s20_7_an_unknown_or_empty_address_opens_local_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway, "#/nowhere");
  expect(new URL(page.url()).hash).toBe("#/local");
  await expect(opened.root.locator(".rv-screen-name")).toHaveText("Local");
  await page.evaluate(() => {
    window.location.hash = "#/settings/elsewhere";
  });
  await expect.poll(() => new URL(page.url()).hash).toBe("#/local");
  await page.goto(`${gateway.origin}/config/#`);
  await expect.poll(() => new URL(page.url()).hash).toBe("#/local");
  await expect(opened.root.locator(".rv-local-split")).toHaveCount(1);
});

/** Posts an `rv-context` to the panel from the stand-in's page. */
async function context(page: Page, origin: string, theme: string, route: unknown): Promise<void> {
  await page.evaluate(
    ([target, look, where]) => {
      const frame = document.getElementById("panel") as HTMLIFrameElement;
      frame.contentWindow?.postMessage({ type: "rv-context", theme: look, route: where }, target);
    },
    [origin, theme, route] as const,
  );
}

test("s20_4_s20_7_workshops_route_opens_its_screen_and_an_unknown_one_opens_local_in_workshops_panel", async ({
  page,
  standIn,
}) => {
  const opened = await inPanel(page, standIn);
  const background = (): Promise<string> =>
    opened.root.locator("body").evaluate((body) => getComputedStyle(body).backgroundColor);
  const dark = await background();
  for (const route of ["#/discover-nothing", "", 42, "#/local"]) {
    await opened.frame().evaluate(() => {
      history.replaceState(null, "", "#/elsewhere");
    });
    await context(page, standIn.origin, "light", route);
    await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/local");
    await expect(opened.root.locator(".rv-screen-name")).toHaveText("Local");
  }
  expect(await background(), "one look, whatever the theme").toBe(dark);
});
