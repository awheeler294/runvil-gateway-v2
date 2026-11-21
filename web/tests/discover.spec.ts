// The Discover screen in both modes (R-72): searching Hugging Face through
// the Gateway with the sort and the type chips (S-20.15), publishers'
// pictures that fail falling back to the page's own mark (S-20.29), a
// repo's versions with "Recommended", the fit badges and "Fits my machine"
// (S-20.16, S-20.17), and downloading with progress, cancel and the
// finished notice, in the version's row and in a browser's title bar
// (S-20.8, S-20.18). The test answers the Gateway's routes itself, as a
// fake Hugging Face behind the Gateway would (directly in a browser,
// through the stand-in Workshop in the panel); publishers' pictures answer
// 404, as the fake Hugging Face's do. The page's timers run on
// Playwright's clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

const GB = 1e9;

/** A card with 8 GB free of 9, 12 GB of memory free, 6 GB of disk free. */
const SYSTEM: Json = {
  cpu: { logical_cores: 16, physical_cores: 8 },
  ram: { total_bytes: 16 * GB, free_bytes: 12 * GB },
  disk: { path: "", total_gb: 999, free_gb: 6, percent_used: 99 },
  gpus: [{ index: 0, name: "Card", total_bytes: 9 * GB, free_bytes: 8 * GB }],
};

/** Hostile markup as a repo's name: no `/`, so it is one name (S-20.29). */
const MARKUP = "<img src=x onerror=alert(1)>";

/** The fake Gateway's state and the calls the page made. */
interface Fake {
  search: Json[];
  versions: Json[];
  downloads: Json[];
  library: Json[];
  started: Json;
  readonly calls: { method: string; path: string; body: string | null }[];
  readonly avatars: string[];
  count(prefix: string): number;
}

async function fakeGateway(page: Page): Promise<Fake> {
  const fake: Fake = {
    search: [],
    versions: [],
    downloads: [],
    library: [],
    started: { id: 1, source: "Qwen/Qwen3-4B-GGUF:Q4_K_M", status: "running", fraction: null, started_by: "download" },
    calls: [],
    avatars: [],
    count: (prefix) => fake.calls.filter((call) => `${call.method} ${call.path}`.startsWith(prefix)).length,
  };
  await page.route("https://huggingface.co/api/avatars/**", async (route: Route) => {
    fake.avatars.push(route.request().url());
    await route.fulfill({ status: 404, contentType: "application/json", body: "{}" });
  });
  await page.route(
    (url) => /\/admin\/(system|library|hf\/|downloads)/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/")) + url.search;
      fake.calls.push({ method: request.method(), path, body: request.postData() });
      const json = (body: unknown, status = 200) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      if (path.startsWith("/admin/system")) {
        await json(SYSTEM);
      } else if (path.startsWith("/admin/library")) {
        await json({ models: fake.library });
      } else if (path.startsWith("/admin/hf/search")) {
        await json(fake.search);
      } else if (path.endsWith("/readme")) {
        // No model card (card.spec.ts tests them): left out (S-20.16).
        await route.fulfill({ status: 404, body: "" });
      } else if (path.endsWith("/versions")) {
        await json({ repo: "Qwen/Qwen3-4B-GGUF", versions: fake.versions, vision: false, default_version: "Q4_K_M", from_disk: false });
      } else if (path.startsWith("/admin/hf/model/")) {
        const id = decodeURIComponent(path.slice("/admin/hf/model/".length));
        // Sizes for "Fits my machine": a 70B model's smallest version is 40 GB.
        const siblings = id.includes("70B") ? [{ rfilename: "Huge-70B-Q4_K_M.gguf", size: 40 * GB }] : [{ rfilename: "Qwen3-4B-Q4_K_M.gguf", size: 2.5 * GB }];
        await json({ id, likes: 42, downloads: 1_234_567, lastModified: "2026-05-01T00:00:00Z", tags: ["gguf", "<i>tag</i>", "chat"], siblings });
      } else if (request.method() === "POST") {
        await json(fake.started, 202);
      } else if (request.method() === "DELETE") {
        await json({ cancelled: true, id: 1 });
      } else {
        await json({ downloads: fake.downloads });
      }
    },
  );
  return fake;
}

const version = (quant: string, size: number, more: Json = {}): Json => ({
  file: `Qwen3-4B-${quant}.gguf`,
  quant,
  size_bytes: size,
  download_bytes: size,
  downloaded: false,
  partly_downloaded: false,
  remaining_bytes: null,
  ...more,
});

/** Opens Discover: in a browser at its address, in the panel by "＋ Add a model" on Local. */
type Open = () => Promise<Opened>;

const browserOpen = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => () => inBrowser(page, gateway, "#/discover");

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async () => {
  const opened = await inPanel(page, standIn);
  await opened.root.locator(".rv-local-add").click();
  return opened;
};

const rows = (root: Root) => root.locator(".rv-disc-row");
const head = (root: Root) => root.locator(".rv-disc-head");
const table = (root: Root) => root.locator(".rv-q-row:not(.rv-q-head)");

async function searchShowsResults(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.library = [{ name: "q", title: "q", repo: "Qwen/Qwen3-4B-GGUF:Q8_0", downloaded: true, state: "unloaded" }];
  fake.search = [
    { id: "Qwen/Qwen3-4B-GGUF", likes: 42, downloads: 1_234_567, lastModified: "2026-05-01T00:00:00Z" },
    { id: `evil/${MARKUP}`, likes: "x", downloads: null },
    { id: "no-slash" },
  ];
  const { root, frame } = await open();
  expect(frame().url()).toContain("#/discover");
  await expect(root.locator(".rv-screen-name")).toHaveText("Add a model");
  await expect(root.locator(".rv-back")).toBeVisible();
  await expect(head(root)).toHaveText("2 results");
  expect(fake.calls.filter((call) => call.path.startsWith("/admin/hf/search")).map((call) => call.path)).toEqual([
    "/admin/hf/search?filter=gguf&sort=downloads&direction=-1&limit=100&full=true",
  ]);
  await expect(root.locator(".rv-disc-title")).toHaveText(["Qwen3-4B-GGUF", MARKUP]);
  await expect(rows(root).first().locator(".rv-disc-have")).toHaveText("✓ Downloaded");
  await expect(rows(root).first().locator(".rv-disc-likes")).toHaveText("♥ 42");
  await expect(rows(root).first().locator(".rv-disc-downloads")).toHaveText("↓ 1.2M");
  await expect(rows(root).first().locator(".rv-disc-updated")).toHaveText("2026-05-01");
  await expect(root.locator(".rv-disc-meta img"), "outside text is text (S-20.29)").toHaveCount(0);
  await expect(root.locator(".rv-disc-mark img"), "one picture per row, nothing else").toHaveCount(2);
  // Publishers' pictures come only from Hugging Face's avatars; a 404 falls back to the page's mark.
  await expect.poll(() => fake.avatars.length).toBeGreaterThan(0);
  for (const url of fake.avatars) {
    expect(url.startsWith("https://huggingface.co/api/avatars/")).toBe(true);
  }
  await expect(rows(root).first().locator("img")).toHaveAttribute("src", "icons/runvil-icon.png");
  await expect(root.locator(".rv-disc-format")).toHaveAttribute("title", "Only GGUF runs on the Gateway today");
  await expect(root.locator(".rv-disc-format option:disabled")).toHaveText(["MLX", "ONNX", "Safetensors"]);

  // Typing searches 0.3 s after the last key; a chip adds one search per tag.
  await root.locator(".rv-disc-search input").fill("qwen3");
  await page.clock.runFor(300);
  await expect.poll(() => fake.count("GET /admin/hf/search?q=qwen3&")).toBe(1);
  await root.locator(".rv-disc-chip", { hasText: "Embedding" }).click();
  await page.clock.runFor(150);
  await expect.poll(() => fake.count("GET /admin/hf/search?q=qwen3&filter=gguf&sort=downloads&direction=-1&limit=100&full=true&pipeline_tag=")).toBe(2);
  await root.locator(".rv-disc-sort").selectOption("lastModified");
  await page.clock.runFor(150);
  await expect.poll(() => fake.count("GET /admin/hf/search?q=qwen3&filter=gguf&sort=lastModified")).toBe(2);
  await root.locator(".rv-disc-chip", { hasText: "All" }).click();
  await expect(root.locator(".rv-disc-chip.rv-on")).toHaveText(["All"]);

  // A pasted repo opens it; nothing found says so.
  fake.search = [];
  await root.locator(".rv-disc-search input").fill("nothing here");
  await page.clock.runFor(300);
  await expect(root.locator(".rv-disc-empty")).toHaveText("No GGUF models match that search.");
  await root.locator(".rv-disc-search input").fill("https://huggingface.co/Qwen/Qwen3-4B-GGUF");
  await page.clock.runFor(300);
  await expect(root.locator(".rv-disc-title")).toHaveText(["Qwen3-4B-GGUF"]);

  // "← Back" returns to Local.
  await root.locator(".rv-back").click();
  await expect.poll(() => frame().url()).toContain("#/local");
}

test("s20_15_s20_29_s20_7_searching_shows_results_as_text_with_pictures_from_hugging_face_only_in_a_browser", async ({ page, gateway }) => {
  await searchShowsResults(page, browserOpen(page, gateway));
});

test("s20_15_s20_29_s20_7_searching_shows_results_as_text_with_pictures_from_hugging_face_only_in_workshops_panel", async ({ page, standIn }) => {
  await searchShowsResults(page, panelOpen(page, standIn));
});

async function versionsTable(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.search = [
    { id: "Qwen/Qwen3-4B-GGUF", likes: 1, downloads: 2 },
    { id: "big/Huge-70B-GGUF", likes: 1, downloads: 2 },
  ];
  fake.versions = [
    version("F16", 16 * GB),
    version("Q4_K_M", 2.5 * GB, { file: "Q4/Qwen3-4B-Q4_K_M-00001-of-00002.gguf" }),
    version("Q8_0", 4.5 * GB, { downloaded: true }),
    version("Q6_K", 5.5 * GB, { download_bytes: 7 * GB }),
  ];
  const { root } = await open();
  const details = root.locator(".rv-disc-details");
  await expect(details.locator(".rv-disc-d-title")).toHaveText("Qwen3-4B-GGUF");
  await expect(details.locator(".rv-disc-spec")).toHaveText(["1.2M downloads", "42 likes", "updated 2026-05-01"]);
  await expect(details.locator(".rv-disc-tag")).toHaveText(["gguf", "<i>tag</i>", "chat"]);
  await expect(details.locator(".rv-q-title:not(.rv-card-title)"), "the versions' heading, not the card's README").toContainText("Available GGUF quantizations");
  await expect(table(root).locator(".rv-q-quant")).toHaveText(["Q4_K_M", "Q8_0", "Q6_K", "F16"]);
  await expect(table(root).nth(2).locator(".rv-q-rec"), "the largest under the card's free memory").toHaveText("Recommended");
  await expect(root.locator(".rv-q-rec")).toHaveCount(1);
  await expect(table(root).first().locator(".rv-q-parts")).toHaveText("2 parts");
  await expect(table(root).locator(".rv-q-size")).toHaveText(["2.3 GiB", "4.2 GiB", "5.1 GiB", "14.9 GiB"]);
  await expect(table(root).locator(".rv-q-fit")).toHaveText(["Fits GPU", "Fits GPU", "Fits GPU", "Too large"]);
  await expect(table(root).nth(1).locator(".rv-q-action")).toHaveText("✓ Downloaded");
  await expect(table(root).nth(2).locator(".rv-q-action"), "7 GB to fetch, 6 GB free").toHaveText("No disk space");
  await expect(table(root).first().locator(".rv-q-download")).toHaveText("↓ Download");

  // "Fits my machine": the 70B guess is hidden, then sizes are checked; "Too large" rows are hidden.
  await root.locator(".rv-disc-fits").click();
  await expect(head(root)).toHaveText("1 of 2 fit this machine");
  await expect(root.locator(".rv-disc-title")).toHaveText(["Qwen3-4B-GGUF"]);
  await expect(table(root)).toHaveCount(3);
  await expect(details.locator(".rv-q-hidden")).toHaveText("1 too large, hidden");

  // A failed version list says so.
  await root.locator(".rv-disc-fits").click();
  await page.route("**/admin/hf/model/big/Huge-70B-GGUF/versions", (route: Route) =>
    route.fulfill({ status: 502, contentType: "application/json", body: JSON.stringify({ error: { message: "no", code: "model_lookup_failed" } }) }),
  );
  await rows(root).nth(1).locator(".rv-disc-pick").click();
  await expect(details.locator(".rv-disc-note")).toHaveText("Could not load quant sizes for this repo.");
}

test("s20_16_s20_17_a_repos_versions_with_recommended_fit_badges_and_fits_my_machine_in_a_browser", async ({ page, gateway }) => {
  await versionsTable(page, browserOpen(page, gateway));
});

test("s20_16_s20_17_a_repos_versions_with_recommended_fit_badges_and_fits_my_machine_in_workshops_panel", async ({ page, standIn }) => {
  await versionsTable(page, panelOpen(page, standIn));
});

async function downloadWithProgress(page: Page, open: Open, mode: "browser" | "panel"): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.search = [{ id: "Qwen/Qwen3-4B-GGUF" }];
  fake.versions = [version("Q4_K_M", 2.5 * GB)];
  const { root } = await open();
  const row = table(root).first();
  await expect(row.locator(".rv-q-download")).toHaveText("↓ Download");
  const running = { id: 1, source: "Qwen/Qwen3-4B-GGUF:Q4_K_M", status: "running", error: null, fraction: 0.4, started_by: "download" };
  fake.downloads = [running];
  await row.locator(".rv-q-download").click();
  await expect.poll(() => fake.calls.find((call) => call.method === "POST")?.body).toBe('{"source":"Qwen/Qwen3-4B-GGUF:Q4_K_M"}');
  await expect(row.locator(".rv-q-pct")).toHaveText("40%");
  const bar = root.locator(".rv-dl-bar");
  if (mode === "browser") {
    await expect(bar.locator(".rv-dl-name")).toHaveText("Qwen/Qwen3-4B-GGUF:Q4_K_M");
    await expect(bar.locator(".rv-dl-pct")).toHaveText("40%");
  } else {
    await expect(bar, "no overall progress in Workshop's panel").toHaveCount(0);
    await expect.poll(() => page.evaluate(() => Reflect.get(window, "rvStandInActions") as string[])).toEqual(["download-started"]);
  }

  // Asked every second while it runs.
  fake.downloads = [{ ...running, fraction: 0.75 }];
  await page.clock.runFor(1_000);
  await expect(row.locator(".rv-q-pct")).toHaveText("75%");

  // ✕ cancels it; the row offers "↓ Download" again.
  fake.downloads = [{ ...running, status: "cancelled", fraction: 0.75 }];
  await row.locator(".rv-q-cancel").click();
  await expect.poll(() => fake.count("DELETE /admin/downloads/1")).toBe(1);
  expect(fake.count("DELETE /admin/downloads/1"), "✕ is sent once").toBe(1);
  await expect(root.locator(".rv-notice-text")).toHaveText(["Download cancelled"]);
  await expect(row.locator(".rv-q-download")).toHaveText("↓ Download");
  await root.locator(".rv-notice-close").click();

  // Started again and finished: a notice, the list asked again, the row "✓ Downloaded".
  fake.downloads = [running];
  await row.locator(".rv-q-download").click();
  await expect(row.locator(".rv-q-pct")).toHaveText("40%");
  const lists = fake.count("GET /admin/library");
  fake.downloads = [{ ...running, status: "done", fraction: 1, model: "Qwen/Qwen3-4B-GGUF:Q4_K_M" }];
  fake.versions = [version("Q4_K_M", 2.5 * GB, { downloaded: true })];
  fake.library = [{ name: "Qwen/Qwen3-4B-GGUF:Q4_K_M", title: "Qwen3-4B-GGUF", repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M", downloaded: true, state: "unloaded" }];
  await page.clock.runFor(1_000);
  await expect(root.locator(".rv-notice-text")).toHaveText(["Download finished: Qwen/Qwen3-4B-GGUF:Q4_K_M"]);
  await expect.poll(() => fake.count("GET /admin/library")).toBeGreaterThan(lists);
  await expect(row.locator(".rv-q-action")).toHaveText("✓ Downloaded");
  await expect(root.locator(".rv-disc-spec-have")).toHaveText("✓ Already downloaded");
  if (mode === "browser") {
    await expect(bar).toBeHidden();
  }

  // It is on the Local list.
  await root.locator(".rv-back").click();
  await expect(root.locator(".rv-local-title")).toHaveText(["Qwen3-4B-GGUF"]);
}

test("s20_18_s20_8_s20_4_c8_2_a_download_shows_progress_cancels_and_finishes_onto_the_local_list_in_a_browser", async ({ page, gateway }) => {
  await downloadWithProgress(page, browserOpen(page, gateway), "browser");
});

test("s20_18_s20_8_s20_4_c8_2_a_download_shows_progress_cancels_and_finishes_onto_the_local_list_in_workshops_panel", async ({ page, standIn }) => {
  await downloadWithProgress(page, panelOpen(page, standIn), "panel");
});

// The page's calls reach the test a moment after the clock fires them, so a
// count is read only once it has settled: never just as the clock reaches a
// due ask (the owner's second full run, 2026-11-20, read 1 while a second
// ask was on its way). While idle the list is asked every 5 seconds: once on
// opening, once more within 6, then nothing is due for 5 seconds, which is
// when the page is hidden.
async function downloadsAskedOnlyWhileShowing(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open();
  const count = (): number => fake.count("GET /admin/downloads");
  const setShowing = (showing: boolean): Promise<void> =>
    opened.frame().evaluate((visible) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (visible ? "visible" : "hidden") });
      document.dispatchEvent(new Event("visibilitychange"));
    }, showing);
  await expect.poll(count).toBe(1);
  await page.clock.runFor(6_000);
  await expect.poll(count, "asked again while showing").toBe(2);
  await setShowing(false);
  await page.clock.runFor(60_000);
  // Long enough for any call fired by the clock to reach the test.
  await page.waitForTimeout(500);
  expect(count(), "nothing is asked while hidden").toBe(2);
  await setShowing(true);
  await expect.poll(count, "asked again once showing").toBe(3);
}

test("s20_5_s20_8_the_downloads_are_asked_only_while_showing_in_a_browser", async ({ page, gateway }) => {
  await downloadsAskedOnlyWhileShowing(page, browserOpen(page, gateway));
});

test("s20_5_s20_8_the_downloads_are_asked_only_while_showing_in_workshops_panel", async ({ page, standIn }) => {
  await downloadsAskedOnlyWhileShowing(page, panelOpen(page, standIn));
});
