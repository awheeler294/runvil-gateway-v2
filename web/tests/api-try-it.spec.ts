// Try it on the API screen (E-2.4, S-2.12, S-3.3, S-20.3; the owner's
// decision 537 and the approved sketch sketches/api-try-it.html;
// milestone 17.1, reading requests): an opened reading route shows the
// orange Try it; it opens with the sign-in pill and its boxes filled from
// the route's examples; Send sends the real request to this Gateway with
// the page's sign-in cookie, never a key, and shows the status in plain
// words, the time, Content-Type, size and ETag and the body; a model the
// Gateway does not know gives 404 and the Gateway's words; the settings
// show keys only as "***"; stopping the Gateway and the endless progress
// stream have the dashed no-Try-it box; a changing route shows Try it
// greyed in this first version. Inside Workshop's panel there is none.

import type { Request } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

/** Opens the API screen from the rail (decision 533). */
async function openApi(opened: Opened): Promise<Root> {
  const { root } = opened;
  await root.locator(".rv-rail-item", { hasText: "API" }).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/api");
  return root;
}

/** Finds the route `key` with the filter and opens it; gives its box. */
async function openRoute(root: Root, key: string, filter: string) {
  await root.locator(".rv-api-filter").fill(filter);
  const box = root.locator(`.rv-api-op[data-key="${key}"]`);
  await box.locator(".rv-api-op-row").click();
  await expect(box).toHaveClass(/rv-open/);
  return box;
}

/** The page's errors, without Chrome's own line for an answer that was a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

test("e2_4_try_it_sends_a_reading_request_and_shows_the_answer_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  await expect(root.locator(".rv-api-note")).toContainText("Open a route and press Try it to send it to this Gateway and see the real answer.");
  const sent: Request[] = [];
  page.on("request", (request) => sent.push(request));

  const box = await openRoute(root, "GET /v1/models", "list_models");
  await expect(box.locator(".rv-try-hint")).toHaveText("Sends a real request to this Gateway; it changes nothing.");
  await box.locator(".rv-try-open").click();
  const tryIt = box.locator(".rv-try");
  await expect(tryIt.locator(".rv-try-title")).toHaveText("Try it");
  // A program on this computer needs no key here (S-3.2), but the page's request carries its sign-in.
  await expect(tryIt.locator(".rv-try-signin")).toHaveText("Sent with this page's sign-in · no key typed or shown");
  await expect(tryIt.locator(".rv-try-nothing")).toHaveText("This route takes nothing: just Send.");
  await expect(tryIt.locator(".rv-try-addr")).toHaveText("GET /v1/models");
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("200 OK");
  await expect(tryIt.locator(".rv-try-plain")).toHaveText("Done.");
  await expect(tryIt.locator(".rv-try-ms")).toHaveText(/^\d+ ms$/);
  await expect(tryIt.locator(".rv-try-facts > span")).toHaveText(["Content-Type", /^application\/json/, "Bytes received", /^\d+$/]);
  await expect(tryIt.locator(".rv-try-body")).toContainText('"object": "list"');
  await expect(tryIt.locator(".rv-try-copy")).toHaveText("Copy");

  // The request: this Gateway's own address, the cookie, never a key.
  const asked = sent.filter((request) => new URL(request.url()).pathname === "/v1/models");
  expect(asked).toHaveLength(1);
  expect(new URL(asked[0]?.url() ?? "").origin).toBe(gateway.origin);
  const headers = await asked[0]?.allHeaders();
  expect(headers?.["authorization"]).toBeUndefined();
  expect(headers?.["x-api-key"]).toBeUndefined();
  expect(headers?.["cookie"]).toContain("runvil-gateway-session=");

  // Close closes it; the route stays open.
  await tryIt.locator(".rv-try-close").click();
  await expect(box.locator(".rv-try")).toHaveCount(0);
  await expect(box.locator(".rv-try-open")).toBeVisible();
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_try_it_an_unknown_model_gives_404_and_the_gateways_words_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const box = await openRoute(root, "GET /v1/models/{id}", "get_model");
  await box.locator(".rv-try-open").click();
  const tryIt = box.locator(".rv-try");
  await expect(tryIt.locator(".rv-try-sec")).toHaveText(["In the address"]);
  const input = tryIt.locator('.rv-try-input[data-id="path:id"]');
  await expect(input).not.toHaveValue("");
  // The address follows the box while typing: `/` as it is, the rest encoded.
  await input.fill("nobody/no-such-model:Q4");
  await expect(tryIt.locator(".rv-try-addr")).toHaveText("GET /v1/models/nobody/no-such-model%3AQ4");
  // An empty address box: Send rests.
  await input.fill("");
  await expect(tryIt.locator(".rv-try-send")).toBeDisabled();
  await input.fill("nobody/no-such-model:Q4");
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("404 Not Found");
  await expect(tryIt.locator(".rv-try-plain")).toHaveText("Not found.");
  await expect(tryIt.locator(".rv-try-why")).toHaveClass(/rv-try-amber/);
  await expect(tryIt.locator(".rv-try-why")).toContainText("nobody/no-such-model:Q4");
  // Try it shows a refusal in its answer, not as a red notice (decision 546).
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_s2_12_try_it_shows_the_settings_with_keys_only_as_stars_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const sent: Request[] = [];
  page.on("request", (request) => sent.push(request));
  const box = await openRoute(root, "GET /admin/config", "get_config");
  await box.locator(".rv-try-open").click();
  const tryIt = box.locator(".rv-try");
  await expect(tryIt.locator(".rv-try-signin")).toHaveText("Sent with this page's sign-in · no key typed or shown");
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("200 OK");
  await expect(tryIt.locator(".rv-try-facts > span").nth(4)).toHaveText("ETag");
  const body = tryIt.locator(".rv-try-body");
  await expect(body).toContainText('"***"');
  expect(await body.textContent()).not.toContain(gateway.apiKey);
  expect(await root.locator("body").textContent()).not.toContain(gateway.apiKey);
  // No request of the page carries a key.
  for (const request of sent) {
    const headers = await request.allHeaders();
    expect(headers["authorization"], request.url()).toBeUndefined();
    expect(headers["x-api-key"], request.url()).toBeUndefined();
  }
  expect(sent.some((request) => new URL(request.url()).pathname === "/admin/config")).toBe(true);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_try_it_none_for_stopping_and_the_endless_stream_and_greyed_for_changes_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const sent: string[] = [];
  page.on("request", (request) => sent.push(new URL(request.url()).pathname));
  const shutdown = await openRoute(root, "POST /shutdown", "shut_down_gateway");
  await expect(shutdown.locator(".rv-try-none")).toHaveText("No Try it here: this stops the Gateway, and this page with it.");
  await expect(shutdown.locator(".rv-try-open")).toHaveCount(0);
  const progress = await openRoute(root, "GET /admin/progress", "stream_progress");
  await expect(progress.locator(".rv-try-none")).toHaveText("No Try it here: this answer is a stream that never ends.");
  await expect(progress.locator(".rv-try-open")).toHaveCount(0);
  const secret = await openRoute(root, "PUT /admin/secrets/{name}", "set_secret");
  await expect(secret.locator(".rv-try-none")).toHaveText("No Try it here: what this route takes is a key, and keys are never typed on this page.");
  // A changing route: Try it greyed, with the first version's line.
  const change = await openRoute(root, "PATCH /admin/settings/{section}", "update_settings_section");
  await expect(change.locator(".rv-try-open")).toBeDisabled();
  await expect(change.locator(".rv-try-hint")).toHaveText("In the first version, Try it is for reading requests (GET) only.");
  // A key header gets no box.
  const load = await openRoute(root, "GET /admin/hf/model/{owner}/{name}", "get_hugging_face_model");
  await load.locator(".rv-try-open").click();
  await expect(load.locator(".rv-try-left-out")).toHaveText("Left out: it carries a key, and keys are never typed here.");
  await expect(load.locator('.rv-try-input[data-id="header:X-Runvil-HF-Token"]')).toHaveCount(0);
  await expect(load.locator(".rv-try-input")).toHaveCount(2);
  expect(sent.filter((path) => ["/shutdown", "/admin/progress", "/admin/settings/server"].includes(path))).toEqual([]);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_try_it_inside_workshops_panel_there_is_none", async ({ page, standIn }) => {
  const opened = await inPanel(page, standIn);
  const root = await openApi(opened);
  await expect(root.locator(".rv-api-panel-only")).toBeVisible();
  await expect(root.locator(".rv-try-open")).toHaveCount(0);
  await expect(root.locator(".rv-try")).toHaveCount(0);
});
