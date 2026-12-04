// The Local screen in both modes (R-72): the list with its filters
// (S-20.9), the selected model's details with the fit badge (S-20.10), and
// Load and Unload with progress (S-20.11). The test answers the Local
// routes and `/admin/system` itself, as the Gateway would (directly in a
// browser, through the stand-in Workshop in the panel); the page's timers
// run on Playwright's clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One call the page made: its route under `/admin/`, query, body and origin. */
interface Call {
  readonly method: string;
  readonly route: string;
  readonly query: string;
  readonly body: string | null;
  readonly origin: string;
}

/** An answer the fake gives: a status and a JSON body. */
interface Reply {
  readonly status: number;
  readonly body: unknown;
}

/** The Local routes and `/admin/system`, answered by the test. */
interface FakeGateway {
  rows: Json[];
  system: Json;
  info: (name: string) => Reply;
  progress: Json;
  /** The load's answer, or "hold" to keep it until `release`. */
  load: Reply | "hold";
  unload: Reply;
  /**
   * The list after the next unload, put in place when that unload arrives
   * (as the Gateway's own list changes), then cleared. Set before pressing
   * Unload instead of `rows`, which a list call the clock has just fired
   * could pick up before the press (the owner's fourth run, 2026-11-20).
   */
  rowsAfterUnload: Json[] | undefined;
  readonly calls: Call[];
  /** Answers the held loads. */
  release(reply: Reply): Promise<void>;
  /** How many calls went to `route`. */
  count(route: string): number;
}

const ROUTES = ["library", "model-info", "load-model", "unload-model", "load-progress", "system"];

const GB = 1e9;

/** A whole `/admin/system` answer: a card with 8 GB free of 9, 12 GB of memory free. */
const SYSTEM: Json = {
  cpu: { logical_cores: 16, physical_cores: 8 },
  ram: { total_bytes: 16 * GB, free_bytes: 12 * GB },
  disk: { path: "", total_gb: 999.99, free_gb: 230.0, percent_used: 77 },
  gpu_backend: "vulkan",
  gpu_source: "list-devices",
  gpu_note: null,
  gpus: [{ index: 0, device: "Vulkan0", vendor: "intel", backend: "vulkan", name: "Card", total_bytes: 9 * GB, free_bytes: 8 * GB, integrated: true }],
  hub: "huggingface",
};

/** A library row (S-9.7) named `name`, downloaded and unloaded unless `more` says. */
function libraryRow(name: string, more: Json = {}): Json {
  return {
    name,
    title: name,
    author: "Qwen",
    quant: "Q4_K_M",
    repo: null,
    downloaded: true,
    size_bytes: 2.5 * GB,
    location: "gateway",
    removable: true,
    files: [""],
    added_by: "config",
    state: "unloaded",
    error: null,
    loaded: false,
    reload_required: false,
    ...more,
  };
}

/** An error envelope (C-11.1). */
function envelope(message: string, code: string): Json {
  return { error: { message, type: "invalid_request_error", code } };
}

async function fakeGateway(page: Page): Promise<FakeGateway> {
  const held: Route[] = [];
  const fake: FakeGateway = {
    rows: [],
    system: SYSTEM,
    info: (name) => ({ status: 200, body: { model: name, name, vision: false, embedding: false, native_context: null } }),
    progress: { phase: "loading", bytes_loaded: 0, bytes_total: 0, fraction: null, error: null },
    load: { status: 200, body: { status: "loaded", evicted: [], context: 32_768, max_context: null } },
    unload: { status: 200, body: { status: "unloaded", was_loaded: true } },
    rowsAfterUnload: undefined,
    calls: [],
    async release(reply) {
      for (const route of held.splice(0)) {
        await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
      }
    },
    count: (route) => fake.calls.filter((one) => one.route === route).length,
  };
  await page.route(
    (url) => ROUTES.some((route) => url.pathname.endsWith(`/admin/${route}`)),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const name = url.pathname.slice(url.pathname.indexOf("/admin/") + "/admin/".length);
      fake.calls.push({ method: request.method(), route: name, query: url.search, body: request.postData(), origin: url.origin });
      const answer = async (reply: Reply): Promise<void> => {
        await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
      };
      if (name === "library") {
        await answer({ status: 200, body: { models: fake.rows } });
      } else if (name === "system") {
        await answer({ status: 200, body: fake.system });
      } else if (name === "model-info") {
        await answer(fake.info(url.searchParams.get("model") ?? ""));
      } else if (name === "load-progress") {
        await answer({ status: 200, body: fake.progress });
      } else if (name === "load-model") {
        const load = fake.load;
        if (load === "hold") {
          held.push(route);
        } else {
          await answer(load);
        }
      } else {
        if (fake.rowsAfterUnload !== undefined) {
          fake.rows = fake.rowsAfterUnload;
          fake.rowsAfterUnload = undefined;
        }
        await answer(fake.unload);
      }
    },
  );
  return fake;
}

/** The page opened, with the origin its calls go to. */
type Open = () => Promise<{ opened: Opened; callsFrom: string }>;

const rows = (root: Root) => root.locator(".rv-local-row");
const details = (root: Root) => root.locator(".rv-local-details");
const action = (root: Root) => details(root).locator(".rv-local-action");

/** The page's errors, without Chrome's own line for an answer the test made a 4xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

/** Checks every call went where the mode sends it (S-20.2, S-20.4). */
function checkOrigins(fake: FakeGateway, origin: string): void {
  expect(fake.calls.length).toBeGreaterThan(0);
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(origin);
  }
}

const LONG = "DeepSeek-V4-Flash-Vision-Exp-GGUF-and-more";
const MARKUP = "<b>bold</b> <img src=x>";

async function listShowsModels(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.rows = [
    libraryRow("qwen", { title: "Qwen3-4B-GGUF", state: "ready", loaded: true }),
    libraryRow("long", { title: LONG }),
    libraryRow("markup", { title: MARKUP, author: "<i>me</i>" }),
    libraryRow("gone", { downloaded: false, size_bytes: 0 }),
    libraryRow("busy", { state: "loading" }),
  ];
  const { opened, callsFrom } = await open();
  const { root } = opened;
  await expect(rows(root)).toHaveCount(5);
  await expect(root.locator(".rv-local-title")).toHaveText(["Qwen3-4B-GGUF", `${LONG.slice(0, 30)}…`, MARKUP, "gone", "busy"]);
  await expect(root.locator(".rv-local-title").nth(1)).toHaveAttribute("title", LONG);
  await expect(root.locator(".rv-local-title").first()).not.toHaveAttribute("title");
  await expect(root.locator(".rv-local-author").nth(2)).toHaveText("<i>me</i>");
  await expect(root.locator(".rv-local-meta b, .rv-local-meta img, .rv-local-meta i"), "outside text is text (R-76)").toHaveCount(0);
  await expect(root.locator(".rv-local-live")).toHaveText(["● Loaded"]);
  await expect(rows(root).first().locator(".rv-local-live")).toHaveCount(1);
  await expect(rows(root).nth(4).locator(".rv-local-status")).toHaveText("Loading…");
  await expect(root.locator(".rv-local-count")).toHaveText("5 models");

  // The filters, with the count of rows shown.
  const filters = root.locator(".rv-local-filter");
  await expect(filters).toHaveText(["All", "Downloaded", "Available"]);
  await expect(filters.first()).toHaveAttribute("aria-pressed", "true");
  await filters.nth(2).click();
  await expect(root.locator(".rv-local-title")).toHaveText(["gone"]);
  await expect(root.locator(".rv-local-count")).toHaveText("1 model");
  await filters.nth(1).click();
  await expect(rows(root)).toHaveCount(4);
  await expect(root.locator(".rv-local-count")).toHaveText("4 models");
  await filters.first().click();
  await expect(rows(root)).toHaveCount(5);

  // A selected row stays selected when the list changes; asked every 5 s.
  await rows(root).nth(1).locator(".rv-local-pick").click();
  await expect(rows(root).nth(1).locator(".rv-local-pick")).toHaveAttribute("aria-current", "true");
  const asked = fake.count("library");
  fake.rows = [libraryRow("qwen", { title: "Qwen3-4B-GGUF" }), ...fake.rows.slice(1)];
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("library")).toBe(asked + 1);
  await expect(root.locator(".rv-local-live")).toHaveCount(0);
  await expect(rows(root).nth(1).locator(".rv-local-pick")).toHaveAttribute("aria-current", "true");
  await expect(details(root).locator(".rv-local-d-title")).toHaveText(LONG);
  checkOrigins(fake, callsFrom);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_9_the_list_shows_every_model_with_its_filters_count_chips_and_kept_selection_in_a_browser", async ({ page, gateway }) => {
  await listShowsModels(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_9_the_list_shows_every_model_with_its_filters_count_chips_and_kept_selection_in_workshops_panel", async ({ page, standIn }) => {
  await listShowsModels(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

const QWEN = "Qwen/Qwen3-4B-GGUF:Q4_K_M";

async function detailsShowTheModel(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.rows = [
    libraryRow(QWEN, { title: "Qwen3-4B-GGUF", repo: QWEN, size_bytes: 2_497_281_120 }),
    libraryRow("mid", { size_bytes: 7 * GB }),
    libraryRow("big", { size_bytes: 50 * GB, state: "ready", loaded: true }),
    libraryRow("gone", { downloaded: false, size_bytes: 0 }),
    libraryRow("failed", { state: "failed", error: "<b>out of memory</b>" }),
  ];
  fake.info = (name) =>
    name === QWEN
      ? { status: 200, body: { model: QWEN, name: QWEN, vision: true, embedding: false, native_context: 32_768 } }
      : { status: 404, body: envelope(`The model \`${name}\` does not exist.`, "model_not_found") };
  const { opened, callsFrom } = await open();
  const { root } = opened;
  const panel = details(root);
  await expect(panel.locator(".rv-local-d-title")).toHaveText("Qwen3-4B-GGUF");
  await expect(panel.locator(".rv-local-d-author")).toHaveText("Qwen");
  await expect(panel.locator(".rv-local-tag")).toHaveText(["Vision", "32k context"]);
  await expect(panel.locator(".rv-local-q")).toHaveText("Q4_K_M");
  await expect(panel.locator(".rv-local-size")).toHaveText("2.5 GB");
  await expect(panel.locator(".rv-fit")).toHaveText("Fits GPU");
  await expect(panel.locator(".rv-fit")).toHaveClass(/rv-fit-ok/);
  await expect(action(root)).toHaveText("Load");
  await expect(action(root)).toBeEnabled();
  await expect(panel.locator(".rv-local-unload")).toBeHidden();
  const infoCalls = () => fake.calls.filter((call) => call.route === "model-info");
  expect(infoCalls().map((call) => call.query)).toEqual(["?model=Qwen%2FQwen3-4B-GGUF%3AQ4_K_M"]);

  // Each badge from the owner's rule: need = size × 1.2.
  const pick = (index: number) => rows(root).nth(index).locator(".rv-local-pick").click();
  await pick(1);
  await expect(panel.locator(".rv-fit")).toHaveText("Partial offload");
  await expect(panel.locator(".rv-local-tag"), "model-info failing leaves the tags out").toHaveCount(0);
  await expect(root.locator(".rv-notice"), "and nothing else changes: no notice (S-20.10)").toHaveCount(0);
  await expect(panel.locator(".rv-local-d-title")).toHaveText("mid");
  await pick(2);
  await expect(panel.locator(".rv-fit")).toHaveText("Too large");
  await expect(panel.locator(".rv-fit")).toHaveClass(/rv-fit-no/);
  await expect(action(root)).toHaveText("✓ Loaded");
  await expect(panel.locator(".rv-local-unload")).toHaveText("Unload");
  await pick(3);
  // The version row's note; Remove from disk has a note of its own (milestone 7.1).
  await expect(panel.locator(".rv-local-quant .rv-local-note")).toHaveText("File not found");
  await expect(action(root)).toBeHidden();
  // size_bytes is 0 when not downloaded, and the badge follows the rule as written.
  await expect(panel.locator(".rv-local-size")).toHaveText("0.0 GB");
  await expect(panel.locator(".rv-fit")).toHaveText("Fits GPU");
  await pick(4);
  await expect(panel.locator(".rv-local-error")).toHaveText("<b>out of memory</b>");
  await expect(panel.locator(".rv-local-error b")).toHaveCount(0);
  await expect(action(root)).toHaveText("Load");

  // Asked once per selection: a new list does not ask again. Nothing above
  // waits for the last selection's call (its details come from the row), and
  // through the stand-in Workshop it can arrive a moment later (run 9,
  // 2026-11-21, KNOWN-PROBLEMS.md), so first wait for all five.
  await expect.poll(() => infoCalls().length, "one call for each of the five selections").toBe(5);
  const asked = infoCalls().length;
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("library")).toBeGreaterThan(1);
  expect(infoCalls().length).toBe(asked);
  checkOrigins(fake, callsFrom);
}

test("s20_10_the_details_show_tags_size_fit_badge_and_the_right_button_in_a_browser", async ({ page, gateway }) => {
  await detailsShowTheModel(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_10_the_details_show_tags_size_fit_badge_and_the_right_button_in_workshops_panel", async ({ page, standIn }) => {
  await detailsShowTheModel(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

async function loadAndUnload(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF" }), libraryRow("other", { state: "ready", loaded: true })];
  fake.load = "hold";
  const { opened, callsFrom } = await open();
  const { root } = opened;
  await expect(action(root)).toHaveText("Load");

  // Load: only the name is sent; progress is asked until the answer.
  fake.progress = { model: QWEN, phase: "loading", bytes_loaded: 42, bytes_total: 100, fraction: 0.42, error: null };
  await action(root).click();
  await expect(action(root)).toHaveText("Loading… 42%");
  await expect(action(root)).toBeDisabled();
  await expect(rows(root).first().locator(".rv-local-status")).toHaveText("Loading…");
  const sent = fake.calls.filter((call) => call.route === "load-model");
  expect(sent.map((call) => [call.method, call.body])).toEqual([["POST", JSON.stringify({ model: QWEN })]]);
  expect(fake.calls.find((call) => call.route === "load-progress")?.query).toBe("?model=Qwen%2FQwen3-4B-GGUF%3AQ4_K_M");
  await action(root).evaluate((button) => Reflect.set(button, "rvMark", true));
  fake.progress = { ...fake.progress, phase: "downloading", fraction: 0.5 };
  await page.clock.runFor(700);
  await expect(action(root)).toHaveText("Downloading… 50%");
  expect(await action(root).evaluate((button) => Reflect.get(button, "rvMark")), "updated in place, not rebuilt").toBe(true);
  await expect(details(root).locator(".rv-local-unload"), "Unload cancels a load (S-10.9)").toBeEnabled();
  await expect(rows(root).first().locator(".rv-local-status")).toHaveText("Downloading…");

  // The answer: "✓ Loaded", the note for the model unloaded to make room,
  // and the list and the title bar asked again at once.
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF", state: "ready", loaded: true }), libraryRow("other")];
  const system = fake.count("system");
  await fake.release({ status: 200, body: { status: "loaded", model: QWEN, evicted: ["other"], context: 32_768, max_context: null } });
  await expect(action(root)).toHaveText("✓ Loaded");
  await expect(rows(root).first().locator(".rv-local-live")).toHaveText("● Loaded");
  const notice = root.locator(".rv-success");
  await expect(notice.locator(".rv-notice-text")).toHaveText("Unloaded other to make room.");
  await expect(notice).toHaveAttribute("role", "status");
  await expect.poll(() => fake.count("system"), "the title bar is asked again").toBeGreaterThan(system);
  const progress = fake.count("load-progress");
  await page.clock.runFor(5_000);
  expect(fake.count("load-progress"), "progress is no longer asked").toBe(progress);

  // Unload: only the name is sent.
  fake.rowsAfterUnload = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF" }), libraryRow("other")];
  await details(root).locator(".rv-local-unload").click();
  await expect(action(root)).toHaveText("Load");
  const unloads = fake.calls.filter((call) => call.route === "unload-model");
  expect(unloads.map((call) => [call.method, call.body])).toEqual([["POST", JSON.stringify({ model: QWEN })]]);
  await expect(details(root).locator(".rv-local-unload")).toBeHidden();

  // A refused unload (the model is answering) leaves it loaded, with the
  // Gateway's own message; pressing "✓ Loaded" unloads too.
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF", state: "ready", loaded: true }), libraryRow("other")];
  await page.clock.runFor(5_000);
  await expect(action(root)).toHaveText("✓ Loaded");
  fake.unload = { status: 409, body: envelope("The model `Qwen3-4B-GGUF` is answering a request.", "model_busy") };
  await action(root).click();
  await expect(root.locator(".rv-error .rv-notice-text")).toHaveText("The model `Qwen3-4B-GGUF` is answering a request.");
  await expect(action(root)).toHaveText("✓ Loaded");
  expect(fake.calls.filter((call) => call.route === "unload-model")).toHaveLength(2);
  checkOrigins(fake, callsFrom);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_11_s20_8_load_shows_progress_then_loaded_and_unload_sends_only_the_name_in_a_browser", async ({ page, gateway }) => {
  await loadAndUnload(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_11_s20_8_load_shows_progress_then_loaded_and_unload_sends_only_the_name_in_workshops_panel", async ({ page, standIn }) => {
  await loadAndUnload(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

async function loadOutlivesItsAnswer(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF" })];
  // As when Workshop stops waiting for the answer after 30 s (C-8.4) while
  // the Gateway goes on loading: no Gateway envelope.
  fake.load = { status: 504, body: "Gateway Timeout" };
  fake.progress = { model: QWEN, phase: "loading", bytes_loaded: 3, bytes_total: 10, fraction: 0.3, error: null };
  const { opened } = await open();
  const { root } = opened;
  await action(root).click();
  await expect.poll(() => fake.count("load-model")).toBe(1);
  await page.clock.runFor(700);
  await expect(action(root)).toHaveText("Loading… 30%");
  await expect(root.locator(".rv-notice"), "no false alarm: the load goes on").toHaveCount(0);
  fake.progress = { ...fake.progress, fraction: 0.2 };
  await page.clock.runFor(700);
  await expect(action(root), "the figure never goes back").toHaveText("Loading… 30%");
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF", state: "ready", loaded: true })];
  fake.progress = { ...fake.progress, phase: "ready", fraction: 1 };
  await page.clock.runFor(700);
  await expect(action(root)).toHaveText("✓ Loaded");
  const progress = fake.count("load-progress");
  await page.clock.runFor(5_000);
  expect(fake.count("load-progress"), "progress is no longer asked").toBe(progress);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
}

async function goodLoadClearsItsFailure(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF" })];
  fake.load = { status: 502, body: envelope("llama-server ran out of graphics memory", "model_load_failed") };
  const { opened } = await open();
  const { root } = opened;
  await action(root).click();
  await expect(root.locator(".rv-error .rv-notice-text")).toHaveText("llama-server ran out of graphics memory");
  // The owner's decision (2026-12-04): a good load of the same model clears its own notice.
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF", state: "ready", loaded: true })];
  fake.load = { status: 200, body: { status: "loaded", evicted: [], context: 32_768, max_context: null } };
  await expect(action(root)).toHaveText("Load");
  await action(root).click();
  await expect(action(root)).toHaveText("✓ Loaded");
  await expect(root.locator(".rv-error")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_6_s20_11_a_good_load_clears_that_models_failed_load_notice_in_a_browser", async ({ page, gateway }) => {
  await goodLoadClearsItsFailure(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_11_a_load_whose_answer_never_came_is_followed_to_its_end_in_a_browser", async ({ page, gateway }) => {
  await loadOutlivesItsAnswer(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_11_a_load_whose_answer_never_came_is_followed_to_its_end_in_workshops_panel", async ({ page, standIn }) => {
  await loadOutlivesItsAnswer(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

async function listAsksOnlyWhileShowing(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.rows = [libraryRow("qwen")];
  const { opened } = await open();
  await expect(rows(opened.root)).toHaveCount(1);
  const setShowing = (showing: boolean): Promise<void> =>
    opened.frame().evaluate((visible) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (visible ? "visible" : "hidden") });
      document.dispatchEvent(new Event("visibilitychange"));
    }, showing);
  const asked = fake.count("library");
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("library"), "asked every 5 seconds").toBe(asked + 1);
  await setShowing(false);
  await page.clock.runFor(60_000);
  expect(fake.count("library"), "nothing is asked while hidden").toBe(asked + 1);
  await setShowing(true);
  await expect.poll(() => fake.count("library"), "asked again once showing").toBe(asked + 2);
}

test("s20_5_s20_9_the_list_is_asked_every_5_seconds_only_while_showing_in_a_browser", async ({ page, gateway }) => {
  await listAsksOnlyWhileShowing(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_5_s20_9_the_list_is_asked_every_5_seconds_only_while_showing_in_workshops_panel", async ({ page, standIn }) => {
  await listAsksOnlyWhileShowing(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});
