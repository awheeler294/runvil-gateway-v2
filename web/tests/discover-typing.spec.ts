// Discover's search box at typing speed (S-20.15), in both modes (R-72).
// Old bug https://github.com/cppalliance/runvil-gateway/issues/22
// (ISSUES-SURVEY.md): the box lost letters when
// typing at a normal speed, because the list refreshed under the typing.
// Here a long query is typed key by key while an earlier search's results
// arrive, the page's timers fire (the downloads and library refresh) and
// further searches go out; the box must keep every letter, and the last
// search must be for the whole text, with its results shown. The test
// answers the Gateway's Discover routes itself (directly in a browser,
// through the stand-in Workshop in the panel); the page's timers run on
// Playwright's clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, inBrowser, inPanel } from "./harness/open.ts";

/** Typed first; a search for it goes out and is held. */
const START = "qwen3";
/** Typed while that search's results arrive and the timers fire. */
const MIDDLE = " coder instruct thirty b";
/** Typed last. */
const END = " active three b gguf quantized";
const FULL = `${START}${MIDDLE}${END}`;

const GB = 1e9;

/** A card with 8 GB free of 9, 12 GB of memory free, 6 GB of disk free. */
const SYSTEM = {
  cpu: { logical_cores: 16, physical_cores: 8 },
  ram: { total_bytes: 16 * GB, free_bytes: 12 * GB },
  disk: { path: "", total_gb: 999, free_gb: 6, percent_used: 99 },
  gpus: [{ index: 0, name: "Card", total_bytes: 9 * GB, free_bytes: 8 * GB }],
};

/** The pause between key presses: a quick typist. */
const KEY_DELAY_MS = 40;

/**
 * A repo name for a search, so each search's results differ: short, since
 * the page shortens long titles on purpose (run 12, 2026-11-21), and each
 * search is the text so far, so its length tells them apart.
 */
const repoFor = (q: string): string => `found/r${q.length}`;

interface Fake {
  /** The `q` of each search, in order ("" for none). */
  readonly searches: string[];
  /** Answers the held search. */
  release(): void;
}

/** Answers Discover's calls; the first search with words is held until `release`. */
async function fakeGateway(page: Page): Promise<Fake> {
  let release: () => void = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  let holding = true;
  const fake: Fake = { searches: [], release: () => release() };
  await page.route("https://huggingface.co/api/avatars/**", (route: Route) =>
    route.fulfill({ status: 404, contentType: "application/json", body: "{}" }),
  );
  await page.route(
    (url) => /\/admin\/(system|library|hf\/|downloads)/.test(url.pathname),
    async (route: Route) => {
      const url = new URL(route.request().url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const json = (body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
      if (path.startsWith("/admin/system")) {
        await json(SYSTEM);
      } else if (path.startsWith("/admin/library")) {
        await json({ models: [] });
      } else if (path.startsWith("/admin/downloads")) {
        await json({ downloads: [] });
      } else if (path.startsWith("/admin/hf/search")) {
        const q = url.searchParams.get("q") ?? "";
        fake.searches.push(q);
        if (q !== "" && holding) {
          holding = false;
          await held;
        }
        await json(q === "" ? [{ id: "open/first-list" }] : [{ id: repoFor(q), likes: 1, downloads: 2 }]);
      } else {
        await route.fulfill({ status: 404, contentType: "application/json", body: "{}" });
      }
    },
  );
  return fake;
}

type Open = () => Promise<Opened>;

async function typingKeepsEveryLetter(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const { root } = await open();
  const box = root.locator(".rv-disc-search input");
  await expect(root.locator(".rv-disc-title")).toHaveText(["first-list"]);

  // A first search goes out and waits for its answer.
  await box.click();
  await page.keyboard.type(START, { delay: KEY_DELAY_MS });
  await page.clock.runFor(300);
  await expect.poll(() => fake.searches.includes(START)).toBe(true);

  // Typing on while its results arrive and the page's timers fire.
  const typing = page.keyboard.type(MIDDLE, { delay: KEY_DELAY_MS });
  await page.waitForTimeout(KEY_DELAY_MS * 5);
  fake.release();
  await page.waitForTimeout(KEY_DELAY_MS * 5);
  await page.clock.runFor(6_000);
  await typing;
  await page.keyboard.type(END, { delay: KEY_DELAY_MS });

  // Every letter is kept, and the last search is for the whole text.
  await expect(box).toHaveValue(FULL);
  await page.clock.runFor(300);
  await expect.poll(() => fake.searches.at(-1)).toBe(FULL);
  await expect(root.locator(".rv-disc-title")).toHaveText([repoFor(FULL).split("/")[1] ?? ""]);
  await expect(box).toHaveValue(FULL);
}

test("s20_15_typing_quickly_while_results_arrive_keeps_every_letter_in_a_browser", async ({ page, gateway }) => {
  await typingKeepsEveryLetter(page, () => inBrowser(page, gateway, "#/discover"));
});

test("s20_15_typing_quickly_while_results_arrive_keeps_every_letter_in_workshops_panel", async ({ page, standIn }) => {
  await typingKeepsEveryLetter(page, async () => {
    const opened = await inPanel(page, standIn);
    await opened.root.locator(".rv-local-add").click();
    return opened;
  });
});
