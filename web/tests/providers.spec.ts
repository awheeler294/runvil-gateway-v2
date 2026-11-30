// Add a model, Remote in both modes (R-72; S-20.19, S-20.7, S-20.29; the
// owner's approved sketch sketches/remote-page.html, parts 1 to 3, and
// decisions 451, 477, 478 and 479): the sheet's states ("Loading the cloud
// model sheet…" asked again every second, no sheet with Refresh, a failed
// Refresh keeping the sheet), "Sheet generated …", the kind chips with
// their counts, the providers (Anthropic and Gemini offered, the real
// logos where allowed, two letters elsewhere), a provider's panel with the
// type and family boxes, ticks, snapshots, "✓ Added" and "✓ Key set" as in
// effect, and "← Back" to Remote. Nothing is staged here (connecting,
// adding and removing: connect.spec.ts). The test
// answers the sheet and connections routes itself (directly in a browser,
// through the stand-in Workshop in the panel); the page's timers run on
// Playwright's clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** Hostile markup as a provider's name (S-20.29). */
const MARKUP = "<img src=x onerror=alert(1)>";

const model = (id: string, more: Json = {}): Json => ({ id, display_name: id, kind: "chat", context_window: 131072, ...more });

const SHEET: Json = {
  generated_at: "2026-11-24T19:03:46Z",
  providers: {
    openai: {
      display_name: "OpenAI",
      tier: "prime",
      status: "ok",
      openai_base_url: "https://api.openai.com/v1",
      models: [
        model("gpt-5.2-mini", { family: "gpt-5.2", released_at: "2026-10-02", images: true, tool_calling: true, thinking: { supported: true } }),
        model("gpt-5.2-mini-2026-08-14", { family: "gpt-5.2", released_at: "2026-08-14", variant_of: "gpt-5.2-mini", variant: "2026-08-14" }),
        model("gpt-4.1-nano", { family: "gpt-4.1", released_at: "2025-04-14", context_window: 1047576, pdf_input: true }),
        model("gpt-image-2", { kind: "image", family: "gpt-image", released_at: "2026-06-10", context_window: null }),
      ],
    },
    gemini: { display_name: "Google Gemini", tier: "prime", status: "ok", openai_base_url: "https://generativelanguage.googleapis.com/v1beta/openai", models: [model("gemini-pro")] },
    soniox: { display_name: "Soniox", tier: "niche", status: "stale", openai_base_url: null, models: [model("stt-rt", { kind: "transcription" })] },
    evil: { display_name: MARKUP, tier: "niche", status: "ok", openai_base_url: "https://evil.example/v1", models: [] },
    anthropic: { display_name: "Anthropic", tier: "prime", status: "ok", openai_base_url: "https://api.anthropic.com/v1/", models: [model("claude-a")] },
  },
};

const ENDPOINTS: Json = {
  revision: "r1",
  supported: { anthropic: "anthropic", openai: "openai", gemini: "gemini" },
  endpoints: [
    { id: "openai", protocol: "openai", base_url: "https://api.openai.com/v1", status: "set", hint: "sk-…7f3a", models: [{ name: "openai/gpt-4.1-nano", upstream: "gpt-4.1-nano" }] },
  ],
};

/** An error envelope (C-11.1). */
const refusal = (status: number, code: string, message: string): { status: number; body: Json } => ({
  status,
  body: { error: { message, type: "server_error", code } },
});

/** The fake sheet and connections routes, and the calls the page made. */
interface Fake {
  /** The answers to `GET /admin/cloud-models`, in order; the last one stays. */
  sheet: { status: number; body: unknown }[];
  /** The answers to the Refresh, in order. */
  refresh: { status: number; body: unknown }[];
  readonly calls: string[];
  count(call: string): number;
}

async function fakeGateway(page: Page): Promise<Fake> {
  const fake: Fake = {
    sheet: [{ status: 200, body: SHEET }],
    refresh: [],
    calls: [],
    count: (call) => fake.calls.filter((one) => one === call).length,
  };
  await page.route(
    (url) => /\/admin\/(cloud-models|endpoints)/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      fake.calls.push(`${request.method()} ${path}${url.search}`);
      const json = (reply: { status: number; body: unknown }) =>
        route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
      if (path === "/admin/endpoints" && request.method() === "GET") {
        await json({ status: 200, body: ENDPOINTS });
      } else if (path === "/admin/cloud-models" && request.method() === "GET") {
        await json(fake.sheet.length > 1 ? (fake.sheet.shift() ?? { status: 500, body: {} }) : (fake.sheet[0] ?? { status: 500, body: {} }));
      } else if (path === "/admin/cloud-models/refresh" && request.method() === "POST") {
        await json(fake.refresh.shift() ?? refusal(500, "not_faked", "not faked"));
      } else {
        await json(refusal(404, "not_found", "not faked"));
      }
    },
  );
  return fake;
}

/** Opens Add a model, Remote: in a browser at its address, in the panel by its address too (Remote's "＋ Add a model" comes with 16.6). */
type Open = () => Promise<Opened>;

const browserOpen = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => () => inBrowser(page, gateway, "#/providers");

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async () => {
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate(() => {
    window.location.hash = "#/providers";
  });
  return opened;
};

const rows = (root: Root) => root.locator(".rv-prov-row");
const panel = (root: Root) => root.locator(".rv-prov-details");
const models = (root: Root) => panel(root).locator(".rv-prov-mrow");

/** Whether the image `selector` in the page's frame loaded. */
async function loaded(opened: Opened, selector: string): Promise<boolean> {
  return opened.frame().evaluate((found) => {
    const image = document.querySelector<HTMLImageElement>(found);
    return image !== null && image.complete && image.naturalWidth > 0;
  }, selector);
}

async function browsingTheSheet(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open();
  const { root } = opened;
  expect(new URL(opened.frame().url()).hash).toBe("#/providers");
  await expect(root.locator(".rv-screen-name")).toHaveText("Add a model");
  // "← Back" returns to Remote (decisions 458 and 479), never to a Settings section.
  await expect(root.locator(".rv-back")).toHaveAttribute("href", "#/remote");

  await expect(root.locator(".rv-prov-generated")).toHaveText("Sheet generated 2026-11-24 19:03 UTC");
  await expect(root.locator(".rv-prov-top .rv-prov-refresh")).toHaveText("Refresh");
  await expect(root.locator(".rv-prov-chip")).toHaveText([
    "All 5",
    "Chat 3",
    "Image 1",
    "Video 0",
    "Speech to text 1",
    "Text to speech 0",
    "Embedding 0",
    "Classify 0",
  ]);
  await expect(root.locator(".rv-prov-head")).toHaveText("5 providers");
  // Anthropic is offered since 16.13 (decision 477); Gemini is offered; outside text is text.
  await expect(rows(root).locator(".rv-prov-name")).toHaveText(["OpenAI", "Google Gemini", "Soniox", MARKUP, "Anthropic"]);
  await expect(rows(root).locator(".rv-prov-count")).toHaveText(["4 models", "1 model", "1 model · stale", "no models", "1 model"]);
  await expect(rows(root).locator(".rv-prov-tier")).toHaveText(["Prime", "Prime", "Niche", "Niche", "Prime"]);
  await expect(rows(root).nth(3).locator(".rv-prov-none")).toHaveText("No models yet");
  // The real logos where allowed (decision 478), each the page's own file; two letters elsewhere.
  await expect(rows(root).nth(0).locator("img")).toHaveAttribute("src", "icons/providers/openai.svg");
  await expect(rows(root).nth(0).locator(".rv-prov-mark")).toHaveClass(/rv-prov-light/);
  await expect(rows(root).nth(2).locator("img")).toHaveClass(/rv-prov-rounded/);
  await expect.poll(() => loaded(opened, ".rv-prov-row img[src='icons/providers/openai.svg']")).toBe(true);
  await expect.poll(() => loaded(opened, ".rv-prov-row img[src='icons/providers/soniox.svg']")).toBe(true);
  await expect(rows(root).nth(1).locator(".rv-prov-letters")).toHaveText("GO");
  await expect(rows(root).nth(4).locator(".rv-prov-letters")).toHaveText("AN");
  await expect(rows(root).nth(4).locator("button")).toBeEnabled();
  await expect(rows(root).locator("img")).toHaveCount(2);
  await expect(panel(root).locator(".rv-prov-ph b")).toHaveText("Select a provider");

  // A chip filters the list.
  await root.locator(".rv-prov-chip", { hasText: "Speech to text" }).click();
  await expect(rows(root).locator(".rv-prov-name")).toHaveText(["Soniox"]);
  await expect(root.locator(".rv-prov-head")).toHaveText("1 provider");
  await root.locator(".rv-prov-chip", { hasText: "Video" }).click();
  await expect(root.locator(".rv-prov-empty")).toHaveText("No providers serve Video yet.");
  await root.locator(".rv-prov-chip", { hasText: "All" }).click();

  // A stale provider's panel.
  await rows(root).nth(2).locator("button").click();
  await expect(panel(root).locator(".rv-prov-dtitle")).toHaveText("Soniox");
  await expect(panel(root).locator(".rv-prov-live")).toHaveText("· stale");
  await expect(panel(root).locator(".rv-prov-stale-note")).toHaveText("Catalog is stale. Models will populate once this provider is refreshed.");

  // OpenAI's panel: the boxes, the models newest first, "✓ Added" and "✓ Key set" as in effect.
  await rows(root).nth(0).locator("button").click();
  await expect(rows(root).nth(0)).toHaveClass(/rv-selected/);
  await expect(panel(root).locator(".rv-prov-dsub span")).toHaveText(["Prime", "4 models", "· live"]);
  await expect(panel(root).locator(".rv-prov-type option")).toHaveText(["Chat", "Image"]);
  await expect(panel(root).locator(".rv-prov-family option")).toHaveText(["All families", "gpt-4.1", "gpt-5.2"]);
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveText("✓ Key set");
  await expect(panel(root).locator(".rv-prov-add")).toHaveText("＋ Add selected (0 of 4)");
  await expect(panel(root).locator(".rv-prov-add")).toBeDisabled();
  await expect(models(root).locator(".rv-prov-mlabel")).toHaveText(["gpt-5.2-mini", "gpt-4.1-nano"]);
  await expect(models(root).nth(0).locator(".rv-prov-mmeta span")).toHaveText(["Chat", "· 2026-10-02"]);
  await expect(models(root).locator(".rv-prov-mctx")).toHaveText(["131K ctx", "1M ctx"]);
  await expect(models(root).nth(0).locator(".rv-prov-mcap")).toHaveText(["Vision", "Tools", "Thinking"]);
  await expect(models(root).nth(1).locator(".rv-prov-added")).toHaveText("✓ Added");
  await expect(models(root).nth(1).locator("input")).toHaveCount(0);

  // Snapshots open under their model, labelled by their variant.
  await models(root).nth(0).locator(".rv-prov-snaps").click();
  await expect(models(root).locator(".rv-prov-mlabel")).toHaveText(["gpt-5.2-mini", "2026-08-14", "gpt-4.1-nano"]);
  await expect(models(root).nth(0).locator(".rv-prov-snaps")).toHaveText("−1 snapshot");

  // Ticks count; nothing is staged by ticking.
  await models(root).nth(0).locator("input").check();
  await models(root).nth(1).locator("input").check();
  await expect(panel(root).locator(".rv-prov-add")).toHaveText("＋ Add selected (2 of 4)");
  await panel(root).locator(".rv-prov-type").selectOption("image");
  await expect(models(root).locator(".rv-prov-mlabel")).toHaveText(["gpt-image-2"]);
  await expect(models(root).locator(".rv-prov-mctx")).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-add")).toHaveText("＋ Add selected (2 of 4)");
  await panel(root).locator(".rv-prov-type").selectOption("chat");
  await panel(root).locator(".rv-prov-family").selectOption("gpt-4.1");
  await expect(models(root).locator(".rv-prov-mlabel")).toHaveText(["gpt-4.1-nano"]);

  // The connections are asked every 5 seconds while showing; nothing else is sent.
  const before = fake.count("GET /admin/endpoints");
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("GET /admin/endpoints")).toBeGreaterThan(before);
  expect(fake.calls.every((call) => call === "GET /admin/endpoints" || call === "GET /admin/cloud-models"), fake.calls.join("\n")).toBe(true);
  expect(fake.count("GET /admin/cloud-models"), "the sheet is read once").toBe(1);
  expect(await opened.frame().evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_19_s20_29_browsing_the_sheet_logos_chips_panel_ticks_snapshots_added_and_key_set_in_a_browser", async ({ page, gateway }) => {
  await browsingTheSheet(page, browserOpen(page, gateway));
});

test("s20_19_s20_29_browsing_the_sheet_logos_chips_panel_ticks_snapshots_added_and_key_set_in_workshops_panel", async ({ page, standIn }) => {
  await browsingTheSheet(page, panelOpen(page, standIn));
});

async function sheetStates(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const loading = refusal(503, "cloud_models_loading", "the cloud model sheet is still downloading");
  fake.sheet = [loading, loading, refusal(502, "cloud_models_unavailable", "cloud model sheet download from x failed: could not connect")];
  const opened = await open();
  const { root } = opened;

  // Still downloading: asked again every second.
  await expect(root.locator(".rv-prov-state-text")).toHaveText("Loading the cloud model sheet…");
  await expect(root.locator(".rv-prov-split")).toBeHidden();
  await expect(root.locator(".rv-prov-top .rv-prov-refresh")).toBeDisabled();
  await page.clock.runFor(1_000);
  await expect.poll(() => fake.count("GET /admin/cloud-models")).toBe(2);
  await page.clock.runFor(1_000);
  await expect.poll(() => fake.count("GET /admin/cloud-models")).toBe(3);

  // No sheet: the Gateway's message, with Refresh; asked no more.
  await expect(root.locator(".rv-prov-state-text")).toHaveText("cloud model sheet download from x failed: could not connect");
  await expect(root.locator(".rv-prov-again")).toHaveText("Refresh");
  await page.clock.runFor(3_000);
  expect(fake.count("GET /admin/cloud-models")).toBe(3);

  // Refresh brings the sheet.
  fake.refresh.push({ status: 200, body: SHEET });
  await root.locator(".rv-prov-again").click();
  await expect(rows(root)).toHaveCount(5);
  await expect(root.locator(".rv-prov-state")).toBeHidden();
  await expect(root.locator(".rv-prov-generated")).toHaveText("Sheet generated 2026-11-24 19:03 UTC");

  // A failed Refresh: the red notice, and the sheet in use stays.
  fake.refresh.push(refusal(502, "cloud_models_unavailable", "cloud model sheet download from x failed: timed out"));
  await root.locator(".rv-prov-top .rv-prov-refresh").click();
  await expect(root.locator(".rv-notice.rv-error .rv-notice-text")).toHaveText("cloud model sheet download from x failed: timed out");
  await expect(rows(root)).toHaveCount(5);
  await expect(root.locator(".rv-prov-top .rv-prov-refresh")).toHaveText("Refresh");
  expect(fake.count("POST /admin/cloud-models/refresh")).toBe(2);
  expect(pageErrors(opened)).toEqual([]);
}

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

test("s20_19_the_sheets_states_loading_no_sheet_refresh_and_a_failed_refresh_in_a_browser", async ({ page, gateway }) => {
  await sheetStates(page, browserOpen(page, gateway));
});

test("s20_19_the_sheets_states_loading_no_sheet_refresh_and_a_failed_refresh_in_workshops_panel", async ({ page, standIn }) => {
  await sheetStates(page, panelOpen(page, standIn));
});
