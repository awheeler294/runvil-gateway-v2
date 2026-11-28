// The Remote page in both modes (R-72; S-20.14, S-20.7, S-20.26, S-20.29;
// the owner's approved sketch sketches/remote-page-v2.html and decisions
// 478 to 480): its rail item (Local, Remote, API, Settings), the kind filters
// with their counts, each connection as a heading row (mark, name, kind,
// address, key chip) with its models under it, a model's panel and a
// connection's panel (address, key chip and hint, its models), "No
// connections yet.", "＋ Add a model" opening the providers list whose
// "← Back" returns here, both lists asked every 5 seconds while showing
// and at once after Apply. No "＋ Add API key" (feature 35); Remove on a
// connection is tested in connect.spec.ts. The test answers the config, connections, sheet and changes
// routes itself (directly in a browser, through the stand-in Workshop in
// the panel); the page's timers run on Playwright's clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** Hostile markup as a provider's name for a model (S-20.29). */
const MARKUP = "<img src=x onerror=alert(1)>";

const CONFIG: Json = {
  revision: "r1",
  settings: {},
  config: {
    endpoint: [{ id: "openai", api_key: "***" }, { id: "lmstudio" }],
    model: [
      { name: "openai/gpt-5.2-mini", kind: "chat", context: 400000, images: true, upstream: "gpt-5.2-mini", endpoints: ["openai"] },
      { name: "lmstudio/qwen3-8b", kind: "chat", context: 32768, upstream: "qwen3-8b", endpoints: ["lmstudio"] },
      { name: "openai/whisper-1", kind: "transcription", upstream: MARKUP, endpoints: ["openai"] },
    ],
  },
};

const ENDPOINTS: Json = {
  revision: "r1",
  supported: { anthropic: "anthropic", openai: "openai" },
  endpoints: [
    {
      id: "openai",
      protocol: "openai",
      base_url: "https://api.openai.com/v1",
      status: "set",
      hint: "sk-…7f3a",
      models: [
        { name: "openai/gpt-5.2-mini", upstream: "gpt-5.2-mini" },
        { name: "openai/whisper-1", upstream: MARKUP },
      ],
    },
    { id: "lmstudio", protocol: "openai", base_url: "http://localhost:1234/v1", status: "missing", hint: null, models: [{ name: "lmstudio/qwen3-8b", upstream: "qwen3-8b" }] },
  ],
};

const SHEET: Json = {
  generated_at: "2026-11-24T19:03:46Z",
  providers: { openai: { display_name: "OpenAI", tier: "prime", status: "ok", openai_base_url: "https://api.openai.com/v1", models: [] } },
};

/** The faked routes, and the calls the page made to them. */
interface Fake {
  config: Json;
  endpoints: Json;
  /** Whether something is staged (the changes bar shows). */
  dirty: boolean;
  readonly calls: string[];
  count(call: string): number;
}

async function fakeGateway(page: Page): Promise<Fake> {
  const fake: Fake = {
    config: CONFIG,
    endpoints: ENDPOINTS,
    dirty: false,
    calls: [],
    count: (call) => fake.calls.filter((one) => one === call).length,
  };
  await page.route(
    (url) => /\/admin\/(config|endpoints|cloud-models|config-dirty|config-pending|config-apply)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const call = `${request.method()} ${path}${url.search}`;
      fake.calls.push(call);
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      if (call === "GET /admin/config") {
        await json(200, fake.config);
      } else if (call === "GET /admin/endpoints") {
        await json(200, fake.endpoints);
      } else if (call === "GET /admin/cloud-models") {
        await json(200, SHEET);
      } else if (call === "GET /admin/config-dirty") {
        await json(200, { dirty: fake.dirty, files: fake.dirty ? ["gateway.toml"] : [], sections: [], revision: "r1" });
      } else if (call === "GET /admin/config-pending") {
        const changes = [{ path: "model.openai/gpt-5.2", running: null, pending: "added", applies: "apply" }];
        await json(200, { pending: true, config: {}, changes, restart_required: false, profile: { active_profile: null }, file_changed_since_staged: false, revision: "r1" });
      } else if (call.startsWith("POST /admin/config-apply")) {
        fake.dirty = false;
        await json(200, { applied: true, reloaded: true, restart_required: false, revision: "r2" });
      } else {
        await json(404, { error: { message: "not faked", type: "invalid_request_error", code: "not_found" } });
      }
    },
  );
  return fake;
}

/** Opens the Remote page: in a browser at its address, in the panel by its address too. */
type Open = () => Promise<Opened>;

const browserOpen = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => () => inBrowser(page, gateway, "#/remote");

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async () => {
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate(() => {
    window.location.hash = "#/remote";
  });
  return opened;
};

const connections = (root: Root) => root.locator(".rv-remote-conn");
const models = (root: Root) => root.locator(".rv-remote-model");
const panel = (root: Root) => root.locator(".rv-remote-details");

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

async function remotePage(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open();
  const { root } = opened;
  expect(new URL(opened.frame().url()).hash).toBe("#/remote");
  await expect(root.locator(".rv-screen-name")).toHaveText("Remote");
  await expect(root.locator(".rv-back")).toBeHidden();

  // The rail: Local, Remote, Profiles, Logs, API, Settings (decisions 479, 533 and 538); Remote is lit.
  const items = root.locator(".rv-rail-item");
  await expect(items.locator(".rv-rail-label")).toHaveText(["Local", "Remote", "Profiles", "Logs", "API", "Settings"]);
  await expect(items.nth(1)).toHaveAttribute("href", "#/remote");
  await expect(items.nth(1).locator(".rv-rail-icon")).toHaveText("☁");
  await expect(items.nth(1)).toHaveAttribute("aria-current", "page");

  // The kind filters with their counts.
  await expect(root.locator(".rv-remote-chip")).toHaveText([
    "All 3",
    "Chat 2",
    "Image 0",
    "Video 0",
    "Speech to text 1",
    "Text to speech 0",
    "Embedding 0",
    "Classify 0",
  ]);
  await expect(root.locator(".rv-remote-head")).toHaveText("2 connections · 3 models");

  // Each connection a heading row, by name, with its models under it.
  await expect(connections(root).locator(".rv-remote-conn-id")).toHaveText(["lmstudio", "openai"]);
  await expect(connections(root).locator(".rv-remote-proto")).toHaveText(["openai", "openai"]);
  await expect(connections(root).locator(".rv-remote-url")).toHaveText(["http://localhost:1234/v1", "https://api.openai.com/v1"]);
  await expect(connections(root).locator(".rv-remote-key")).toHaveText(["No key", "Key set"]);
  await expect(root.locator(".rv-remote-rows > li .rv-remote-conn-id, .rv-remote-rows > li .rv-remote-name")).toHaveText([
    "lmstudio",
    "lmstudio/qwen3-8b",
    "openai",
    "openai/gpt-5.2-mini",
    "openai/whisper-1",
  ]);
  await expect(models(root).locator(".rv-remote-sub")).toHaveText(["lmstudio", "openai · key set", "openai · key set"]);
  await expect(models(root).locator(".rv-remote-ctx")).toHaveText(["33K ctx", "400K ctx", ""]);
  // OpenAI's logo (decision 478), two letters elsewhere.
  await expect(connections(root).nth(1).locator("img")).toHaveAttribute("src", "icons/providers/openai.svg");
  await expect(connections(root).nth(0).locator(".rv-prov-letters")).toHaveText("LM");

  // The first model's panel: name, tags, "API", the provider's name; no "＋ Add API key" yet (feature 35).
  await expect(models(root).nth(0)).toHaveClass(/rv-selected/);
  await expect(panel(root).locator(".rv-remote-dtitle")).toHaveText("lmstudio/qwen3-8b");
  await expect(panel(root).locator(".rv-remote-dsub")).toHaveText("lmstudio");
  await expect(panel(root).locator(".rv-remote-tag")).toHaveText(["33K context", "Chat"]);
  await expect(panel(root).locator(".rv-remote-api")).toHaveText("API");
  await expect(panel(root).locator(".rv-remote-upstream")).toHaveText("qwen3-8b");
  await expect(root.getByText("Add API key")).toHaveCount(0);

  await models(root).nth(1).locator("button").click();
  await expect(panel(root).locator(".rv-remote-dtitle")).toHaveText("openai/gpt-5.2-mini");
  await expect(panel(root).locator(".rv-remote-dsub")).toHaveText("openai · key set");
  await expect(panel(root).locator(".rv-remote-tag")).toHaveText(["400K context", "Vision", "Chat"]);
  await models(root).nth(2).locator("button").click();
  await expect(panel(root).locator(".rv-remote-upstream")).toHaveText(MARKUP);
  await expect(panel(root).locator(".rv-remote-tag")).toHaveText(["Speech to text"]);

  // A connection's panel: its address, key chip and hint, its models, and Remove (asking first: connect.spec.ts).
  await connections(root).nth(1).locator("button").click();
  await expect(connections(root).nth(1)).toHaveClass(/rv-selected/);
  await expect(models(root).and(root.locator(".rv-selected"))).toHaveCount(0);
  await expect(panel(root).locator(".rv-remote-dtitle")).toHaveText("openai");
  await expect(panel(root).locator(".rv-remote-proto")).toHaveText("openai");
  await expect(panel(root).locator(".rv-remote-durl")).toHaveText("https://api.openai.com/v1");
  await expect(panel(root).locator(".rv-remote-key")).toHaveText("Key set");
  await expect(panel(root).locator(".rv-remote-hint")).toHaveText("sk-…7f3a");
  await expect(panel(root).locator(".rv-remote-epmodel")).toHaveText(["openai/gpt-5.2-mini← gpt-5.2-mini", `openai/whisper-1← ${MARKUP}`]);
  await expect(panel(root).locator("button")).toHaveText(["Remove"]);
  await connections(root).nth(0).locator("button").click();
  await expect(panel(root).locator(".rv-remote-key")).toHaveText("No key");
  await expect(panel(root).locator(".rv-remote-hint")).toHaveCount(0);

  // A filter keeps the connections and shows only their models of that kind.
  await root.locator(".rv-remote-chip", { hasText: "Speech to text" }).click();
  await expect(root.locator(".rv-remote-chip.rv-on")).toHaveText("Speech to text 1");
  await expect(connections(root)).toHaveCount(2);
  await expect(models(root).locator(".rv-remote-name")).toHaveText(["openai/whisper-1"]);
  await expect(root.locator(".rv-remote-head")).toHaveText("2 connections · 1 model");
  await root.locator(".rv-remote-chip", { hasText: "All" }).click();

  // Both lists asked every 5 seconds while showing, and again at once after Apply.
  const config = fake.count("GET /admin/config");
  const endpoints = fake.count("GET /admin/endpoints");
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("GET /admin/config")).toBeGreaterThan(config);
  await expect.poll(() => fake.count("GET /admin/endpoints")).toBeGreaterThan(endpoints);
  fake.dirty = true;
  await page.clock.runFor(5_000);
  await expect(root.locator(".rv-cbar")).toBeVisible();
  fake.config = { ...CONFIG, config: { ...(CONFIG["config"] as Json), model: [] } };
  fake.endpoints = { ...ENDPOINTS, endpoints: [] };
  await root.locator(".rv-cbar-apply").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  await expect(root.locator(".rv-remote-empty")).toHaveText("No connections yet.");
  await expect(root.locator(".rv-remote-head")).toHaveText("0 connections · 0 models");
  await expect(panel(root).locator(".rv-remote-dtitle")).toHaveCount(0);
  fake.config = CONFIG;
  fake.endpoints = ENDPOINTS;
  await page.clock.runFor(5_000);
  await expect(connections(root)).toHaveCount(2);

  // "＋ Add a model" opens the providers list; its "← Back" returns here, Remote lit meanwhile.
  await root.locator(".rv-remote-add").click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/providers");
  await expect(root.locator(".rv-screen-name")).toHaveText("Add a model");
  await expect(root.locator(".rv-rail-item.rv-active .rv-rail-label")).toHaveText("Remote");
  await expect(root.locator(".rv-back")).toHaveAttribute("href", "#/remote");
  await root.locator(".rv-back").click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/remote");
  await expect(root.locator(".rv-screen-name")).toHaveText("Remote");
  await expect(connections(root)).toHaveCount(2);

  // A connection's id, address and hint are shown as text, never as markup (S-20.29).
  fake.config = { ...CONFIG, config: { ...(CONFIG["config"] as Json), model: [] } };
  fake.endpoints = {
    ...ENDPOINTS,
    endpoints: [{ id: MARKUP, protocol: "openai", base_url: `https://x.example/${MARKUP}`, status: "set", hint: MARKUP, models: [] }],
  };
  await page.clock.runFor(5_000);
  await expect(connections(root).locator(".rv-remote-conn-id")).toHaveText([MARKUP]);
  await expect(connections(root).locator(".rv-remote-url")).toHaveText([`https://x.example/${MARKUP}`]);
  await connections(root).nth(0).locator("button").click();
  await expect(panel(root).locator(".rv-remote-dtitle")).toHaveText(MARKUP);
  await expect(panel(root).locator(".rv-remote-durl")).toHaveText(`https://x.example/${MARKUP}`);
  await expect(panel(root).locator(".rv-remote-hint")).toHaveText(MARKUP);
  await expect(panel(root).locator(".rv-remote-nomodels")).toHaveText("No models.");
  await expect(root.locator("img[src='x']")).toHaveCount(0);

  // Only reads, and the one Apply; nothing kept in the browser.
  const allowed = /^(GET \/admin\/(config|endpoints|cloud-models|config-dirty|config-pending)|POST \/admin\/config-apply\?revision=r1)$/;
  expect(fake.calls.every((call) => allowed.test(call)), fake.calls.join("\n")).toBe(true);
  expect(await opened.frame().evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_14_s20_26_s20_7_the_remote_page_lists_connections_and_their_models_in_a_browser", async ({ page, gateway }) => {
  await remotePage(page, browserOpen(page, gateway));
});

test("s20_14_s20_26_s20_7_the_remote_page_lists_connections_and_their_models_in_workshops_panel", async ({ page, standIn }) => {
  await remotePage(page, panelOpen(page, standIn));
});
