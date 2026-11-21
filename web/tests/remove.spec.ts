// Remove from disk on the Local screen, in both modes (R-72): the page asks
// first in its own panel, saying what it frees (S-20.12, S-20.13, from
// `POST /admin/library/remove-preview`, else the row's size); Cancel sends
// nothing; Remove sends only the model's name, says what was freed and asks
// the list and the free space again; a refusal is shown with the Gateway's
// message; a model not removable is greyed with its note. The test answers
// the routes itself, as the Gateway would (directly in a browser, through
// the stand-in Workshop in the panel).

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One call the page made: its route under `/admin/`, body and origin. */
interface Call {
  readonly method: string;
  readonly route: string;
  readonly body: string | null;
  readonly origin: string;
}

/** An answer the fake gives: a status and a JSON body. */
interface Reply {
  readonly status: number;
  readonly body: unknown;
}

/** The routes the Local screen calls, answered by the test. */
interface FakeGateway {
  rows: Json[];
  preview: Reply;
  remove: Reply;
  /**
   * The list after the next removal, put in place when that removal
   * arrives (as the Gateway's own list changes), then cleared, so a list
   * call made just before the press cannot pick it up early.
   */
  rowsAfterRemove: Json[] | undefined;
  readonly calls: Call[];
  count(route: string): number;
}

const ROUTES = ["library", "model-info", "library/remove", "library/remove-preview", "load-progress", "system"];

const GB = 1e9;
const QWEN = "Qwen/Qwen3-4B-GGUF:Q4_K_M";

const SYSTEM: Json = {
  cpu: { logical_cores: 16, physical_cores: 8 },
  ram: { total_bytes: 16 * GB, free_bytes: 12 * GB },
  disk: { path: "", total_gb: 999.99, free_gb: 230.0, percent_used: 77 },
  gpu_backend: "vulkan",
  gpu_source: "list-devices",
  gpu_note: null,
  gpus: [],
  hub: "huggingface",
};

/** A library row (S-9.7): a removable download unless `more` says. */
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
    added_by: "download",
    state: "unloaded",
    error: null,
    loaded: false,
    reload_required: false,
    ...more,
  };
}

async function fakeGateway(page: Page): Promise<FakeGateway> {
  const fake: FakeGateway = {
    rows: [],
    preview: { status: 200, body: { repo: "Qwen/Qwen3-4B-GGUF", version: "Q4_K_M", freed_bytes: 1.2 * GB } },
    remove: { status: 200, body: { removed: QWEN, freed_bytes: 1.2 * GB } },
    rowsAfterRemove: undefined,
    calls: [],
    count: (route) => fake.calls.filter((one) => one.route === route).length,
  };
  await page.route(
    (url) => ROUTES.some((route) => url.pathname.endsWith(`/admin/${route}`)),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const name = url.pathname.slice(url.pathname.indexOf("/admin/") + "/admin/".length);
      fake.calls.push({ method: request.method(), route: name, body: request.postData(), origin: url.origin });
      if (name === "library/remove" && fake.rowsAfterRemove !== undefined) {
        fake.rows = fake.rowsAfterRemove;
        fake.rowsAfterRemove = undefined;
      }
      const reply: Reply =
        name === "library"
          ? { status: 200, body: { models: fake.rows } }
          : name === "system"
            ? { status: 200, body: SYSTEM }
            : name === "library/remove-preview"
              ? fake.preview
              : name === "library/remove"
                ? fake.remove
                : { status: 200, body: { model: name, vision: false, embedding: false, native_context: null } };
      await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
    },
  );
  return fake;
}

/** The page opened, with the origin its calls go to. */
type Open = () => Promise<{ opened: Opened; callsFrom: string }>;

const details = (root: Root) => root.locator(".rv-local-details");
const rows = (root: Root) => root.locator(".rv-local-row");

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

async function removeAsksFirst(page: Page, open: Open): Promise<void> {
  const fake = await fakeGateway(page);
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF", repo: QWEN })];
  const { opened, callsFrom } = await open();
  const { root } = opened;
  const panel = details(root);
  const remove = panel.locator(".rv-local-remove");
  await expect(remove).toHaveText("Remove from disk");
  await expect(panel.locator(".rv-local-frees")).toHaveText("Frees 1.2 GB");
  const preview = fake.calls.filter((call) => call.route === "library/remove-preview");
  expect(preview.map((call) => [call.method, JSON.parse(call.body ?? "null")])).toEqual([
    ["POST", { repo: "Qwen/Qwen3-4B-GGUF", version: "Q4_K_M" }],
  ]);
  await expect(remove).toBeEnabled();

  // It asks first, in its own panel; Cancel sends nothing.
  await remove.click();
  const question = panel.locator(".rv-local-question");
  await expect(question).toHaveText("Remove Qwen3-4B-GGUF Q4_K_M from disk? This frees 1.2 GB.");
  await panel.locator(".rv-local-confirm-cancel").click();
  await expect(question).toBeHidden();
  expect(fake.count("library/remove")).toBe(0);

  // Remove sends only the name, says what was freed, and asks again.
  await remove.click();
  const listed = fake.count("library");
  const system = fake.count("system");
  fake.rowsAfterRemove = [];
  await panel.locator(".rv-local-confirm-remove").click();
  await expect(root.locator(".rv-notice")).toContainText("Removed Qwen3-4B-GGUF: 1.2 GB freed");
  const sent = fake.calls.filter((call) => call.route === "library/remove");
  expect(sent.map((call) => [call.method, call.body])).toEqual([["POST", JSON.stringify({ model: QWEN })]]);
  await expect.poll(() => fake.count("library")).toBeGreaterThan(listed);
  await expect.poll(() => fake.count("system")).toBeGreaterThan(system);
  await expect(rows(root)).toHaveCount(0);
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_12_s20_13_remove_asks_first_says_what_it_frees_and_asks_the_list_again_in_a_browser", async ({ page, gateway }) => {
  await removeAsksFirst(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_12_s20_13_remove_asks_first_says_what_it_frees_and_asks_the_list_again_in_workshops_panel", async ({ page, standIn }) => {
  await removeAsksFirst(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

const REFUSAL = "'Qwen3-4B-GGUF' was not removed: <b>busy</b>";

async function refusalsAndGreyedRows(page: Page, open: Open): Promise<void> {
  const fake = await fakeGateway(page);
  fake.rows = [libraryRow(QWEN, { title: "Qwen3-4B-GGUF", repo: QWEN }), libraryRow("mine", { removable: false, added_by: "config" })];
  // A failed preview falls back to the row's size (S-20.13).
  fake.preview = { status: 500, body: { error: { message: "disk", type: "server_error", code: "blocking_task_failed" } } };
  fake.remove = { status: 409, body: { error: { message: REFUSAL, type: "invalid_request_error", code: "model_busy" } } };
  const { opened } = await open();
  const { root } = opened;
  const panel = details(root);
  await expect(panel.locator(".rv-local-frees")).toHaveText("Frees 2.5 GB");
  await expect(root.locator(".rv-notice"), "a failed preview shows nothing").toHaveCount(0);
  await panel.locator(".rv-local-remove").click();
  await expect(panel.locator(".rv-local-question")).toHaveText("Remove Qwen3-4B-GGUF Q4_K_M from disk? This frees 2.5 GB.");
  await panel.locator(".rv-local-confirm-remove").click();
  await expect(root.locator(".rv-notice")).toContainText(REFUSAL);
  await expect(root.locator(".rv-notice b"), "the message is text (R-76)").toHaveCount(0);
  await expect(rows(root)).toHaveCount(2);
  await expect(panel.locator(".rv-local-remove")).toBeEnabled();

  // A model Remove from disk would not delete: greyed, with its note.
  await rows(root).nth(1).locator(".rv-local-pick").click();
  await expect(panel.locator(".rv-local-remove")).toBeDisabled();
  await expect(panel.locator(".rv-local-manage .rv-local-note")).toHaveText("Stored outside the Gateway's models folder; not removed here.");
  await expect(panel.locator(".rv-local-frees")).toBeHidden();
  expect(fake.count("library/remove")).toBe(1);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_12_a_refusal_shows_its_message_and_a_model_not_removable_is_greyed_in_a_browser", async ({ page, gateway }) => {
  await refusalsAndGreyedRows(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_12_a_refusal_shows_its_message_and_a_model_not_removable_is_greyed_in_workshops_panel", async ({ page, standIn }) => {
  await refusalsAndGreyedRows(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});
