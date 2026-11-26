// The providers' marks on Add a model, Remote in both modes (R-72; S-20.19,
// decisions 477 and 478; web/src/icons/providers/README.md): a real logo
// where one is allowed, the page's own file, in the list and in the panel;
// OpenAI's and Baidu's on a light tile, a white one on the design's dark
// tile; never shown larger than Runvil's own mark in the title bar; and a
// provider with no allowed logo showing its two letters in both places.
// The test answers the sheet and connections routes itself.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

const provider = (name: string, displayName: string): Json => ({
  display_name: displayName,
  tier: "prime",
  status: "ok",
  openai_base_url: `https://${name}.example/v1`,
  models: [{ id: `${name}-chat`, display_name: `${name}-chat`, kind: "chat", context_window: 131072 }],
});

const SHEET: Json = {
  generated_at: "2026-11-24T19:03:46Z",
  providers: {
    openai: provider("openai", "OpenAI"),
    baidu: provider("baidu", "Baidu"),
    mistral: provider("mistral", "Mistral AI"),
    groq: provider("groq", "Groq"),
  },
};

/** Answers the sheet and the connections (none in effect). */
async function fakeGateway(page: Page): Promise<void> {
  await page.route(
    (url) => /\/admin\/(cloud-models|endpoints)$/.test(url.pathname),
    async (route: Route) => {
      const sheet = new URL(route.request().url()).pathname.endsWith("/cloud-models");
      const body = sheet ? SHEET : { revision: "r1", supported: {}, endpoints: [] };
      await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
    },
  );
}

type Open = () => Promise<Opened>;

const browserOpen = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => () => inBrowser(page, gateway, "#/providers");

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async () => {
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate(() => {
    window.location.hash = "#/providers";
  });
  return opened;
};

const row = (root: Root, name: string) => root.locator(".rv-prov-row", { hasText: name });

/** What the page shows of the element `selector`: its drawn width and height, background, and whether an image loaded. */
async function shown(opened: Opened, selector: string): Promise<{ width: number; height: number; background: string; loaded: boolean }> {
  return opened.frame().evaluate((found) => {
    const element = document.querySelector<HTMLElement>(found);
    if (element === null) {
      return { width: -1, height: -1, background: `no element ${found}`, loaded: false };
    }
    const box = element.getBoundingClientRect();
    const loaded = element instanceof HTMLImageElement && element.complete && element.naturalWidth > 0;
    return { width: box.width, height: box.height, background: getComputedStyle(element).backgroundColor, loaded };
  }, selector);
}

const LIGHT = "rgb(255, 255, 255)";
const DARK = "rgb(12, 14, 20)";

async function marks(page: Page, open: Open): Promise<void> {
  await fakeGateway(page);
  const opened = await open();
  const { root } = opened;
  await expect(root.locator(".rv-prov-row")).toHaveCount(4);
  const runvil = await shown(opened, ".rv-mark");
  expect(runvil.width).toBe(32);

  // The list: OpenAI and Baidu on a light tile, Mistral's white logo on the dark tile.
  for (const [name, file, background] of [
    ["OpenAI", "openai", LIGHT],
    ["Baidu", "baidu", LIGHT],
    ["Mistral AI", "mistral", DARK],
  ] as const) {
    const image = `.rv-prov-row img[src='icons/providers/${file}.svg']`;
    await expect(row(root, name).locator("img")).toHaveAttribute("src", `icons/providers/${file}.svg`);
    await expect.poll(async () => (await shown(opened, image)).loaded, `${file} loads`).toBe(true);
    const logo = await shown(opened, image);
    expect(logo.width, `${file} no larger than Runvil's mark`).toBeLessThanOrEqual(runvil.width);
    expect(logo.height).toBeLessThanOrEqual(runvil.height);
    expect((await shown(opened, `.rv-prov-row:has(img[src='icons/providers/${file}.svg']) .rv-prov-mark`)).background, file).toBe(background);
  }
  // No allowed logo: two letters, no picture.
  await expect(row(root, "Groq").locator(".rv-prov-letters")).toHaveText("GR");
  await expect(row(root, "Groq").locator("img")).toHaveCount(0);

  // The panel: the same marks, larger tile, still no larger than Runvil's mark.
  for (const [name, file, background] of [
    ["OpenAI", "openai", LIGHT],
    ["Baidu", "baidu", LIGHT],
    ["Mistral AI", "mistral", DARK],
  ] as const) {
    await row(root, name).locator("button").click();
    const image = ".rv-prov-dlogo img";
    await expect(root.locator(image)).toHaveAttribute("src", `icons/providers/${file}.svg`);
    await expect.poll(async () => (await shown(opened, image)).loaded, `${file} loads in the panel`).toBe(true);
    const logo = await shown(opened, image);
    expect(logo.width, `${file} in the panel no larger than Runvil's mark`).toBeLessThanOrEqual(runvil.width);
    expect(logo.height).toBeLessThanOrEqual(runvil.height);
    expect((await shown(opened, ".rv-prov-dlogo")).background, file).toBe(background);
  }
  await row(root, "Groq").locator("button").click();
  await expect(root.locator(".rv-prov-dtitle")).toHaveText("Groq");
  await expect(root.locator(".rv-prov-dlogo .rv-prov-letters")).toHaveText("GR");
  await expect(root.locator(".rv-prov-dlogo img")).toHaveCount(0);
  expect(opened.errors).toEqual([]);
}

test("s20_19_providers_show_allowed_logos_on_their_tiles_no_larger_than_runvils_mark_else_two_letters_in_a_browser", async ({ page, gateway }) => {
  await marks(page, browserOpen(page, gateway));
});

test("s20_19_providers_show_allowed_logos_on_their_tiles_no_larger_than_runvils_mark_else_two_letters_in_workshops_panel", async ({ page, standIn }) => {
  await marks(page, panelOpen(page, standIn));
});
