// Try it on the API screen (E-2.4, S-2.12, S-3.3, S-20.3; the owner's
// decision 537 and the approved sketch sketches/api-try-it.html;
// milestone 17.1, reading requests): an opened reading route shows the
// orange Try it; it opens with the sign-in pill and its boxes filled from
// the route's examples; Send sends the real request to this Gateway with
// the page's sign-in cookie, never a key, and shows the status in plain
// words, the time, Content-Type, size and ETag and the body; a model the
// Gateway does not know gives 404 and the Gateway's words; the settings
// show keys only as "***"; stopping the Gateway and the endless progress
// stream have the dashed no-Try-it box. Inside Workshop's panel there is none.
// Milestone 17.2, changing requests: Send… asks "Are you sure?" first
// (Cancel, Esc and Yes), a staged change reaches the orange bar, a bad value
// gives 422 with what to fix, a change made elsewhere first gives 412 and
// "Read again", Apply asks in red, a dry run sends at once, and a key typed
// in a body is never sent. No test presses Yes on a route that downloads or
// installs. Milestone 17.3, POSTs that change no settings: the lighter
// "Are you sure?" (no red) for a web search and a chat, Cancel sending
// nothing (nothing reaches Brave or a provider); a chat is sent whole:
// "stream": true is never sent, a chat with no stream shows and sends
// "stream": false (Yes only for a model the Gateway does not have: 404).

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

test("e2_4_try_it_none_for_stopping_and_the_endless_stream_in_a_browser", async ({ page, gateway }) => {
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
  // A POST that changes no settings (17.3): Try it, with its own line; nothing sent by opening the route.
  const change = await openRoute(root, "POST /admin/reveal", "reveal_model");
  await expect(change.locator(".rv-try-open")).toBeEnabled();
  await expect(change.locator(".rv-try-hint")).toHaveText("Sends a real request that changes no settings; you are asked first.");
  // A key header gets no box.
  const load = await openRoute(root, "GET /admin/hf/model/{owner}/{name}", "get_hugging_face_model");
  await load.locator(".rv-try-open").click();
  await expect(load.locator(".rv-try-left-out")).toHaveText("Left out: it carries a key, and keys are never typed here.");
  await expect(load.locator('.rv-try-input[data-id="header:X-Runvil-HF-Token"]')).toHaveCount(0);
  await expect(load.locator(".rv-try-input")).toHaveCount(2);
  expect(sent.filter((path) => ["/shutdown", "/admin/progress", "/admin/reveal"].includes(path))).toEqual([]);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_try_it_inside_workshops_panel_there_is_none", async ({ page, standIn }) => {
  const opened = await inPanel(page, standIn);
  const root = await openApi(opened);
  await expect(root.locator(".rv-api-panel-only")).toBeVisible();
  await expect(root.locator(".rv-try-open")).toHaveCount(0);
  await expect(root.locator(".rv-try")).toHaveCount(0);
});

/** Calls the test Gateway from outside the page, with its key, as another program would. */
async function outside(gateway: { origin: string; apiKey: string }, method: string, path: string, body?: unknown): Promise<unknown> {
  const init: RequestInit = { method, headers: { authorization: `Bearer ${gateway.apiKey}`, "content-type": "application/json" } };
  if (body !== undefined) {
    init.body = JSON.stringify(body);
  }
  const answer = await fetch(`${gateway.origin}${path}`, init);
  expect(answer.status, path).toBeLessThan(300);
  return answer.json();
}

/** Opens Try it on `PATCH /admin/settings/{section}`, the revision filled in; gives its box. */
async function settingsChange(root: Root) {
  const box = await openRoute(root, "PATCH /admin/settings/{section}", "update_settings_section");
  await expect(box.locator(".rv-try-hint")).toHaveText("Sends a real request that changes something; you are asked first.");
  await box.locator(".rv-try-open").click();
  const tryIt = box.locator(".rv-try");
  await expect(tryIt.locator('.rv-try-input[data-id="path:section"]')).toHaveValue("server");
  await expect(tryIt.locator('.rv-try-input[data-id="query:revision"]')).not.toHaveValue("");
  await expect(tryIt.locator('.rv-try-input[data-id="header:If-Match"]')).toHaveValue("");
  return tryIt;
}

test("e2_4_try_it_a_settings_change_asks_first_then_stages_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const sent: Request[] = [];
  page.on("request", (request) => sent.push(request));
  const changes = () => sent.filter((request) => request.method() === "PATCH");
  const tryIt = await settingsChange(root);
  await expect(tryIt.locator(".rv-try-body-box")).toHaveValue(/"log_level"/);
  await tryIt.locator(".rv-try-body-box").fill('{"log_level": "debug"}');
  const send = tryIt.locator(".rv-try-send");
  await expect(send).toHaveText("Send…");

  // Are you sure? Cancel has the focus; Esc and Cancel send nothing.
  await send.click();
  const dialog = root.locator('.rv-sure[role="dialog"]');
  await expect(dialog.locator(".rv-sure-title")).toHaveText("Are you sure?");
  await expect(dialog.locator(".rv-sure-what")).toContainText('This stages a change to your [server] settings: log_level becomes "debug".');
  await expect(dialog.locator(".rv-sure-request")).toContainText("Cookie: (this page's sign-in, not shown)");
  await expect(dialog.locator(".rv-sure-cancel")).toBeFocused();
  // The focus stays in the dialog.
  await page.keyboard.press("Tab");
  await expect(dialog.locator(".rv-sure-yes")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(dialog.locator(".rv-sure-cancel")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await send.click();
  await dialog.locator(".rv-sure-cancel").click();
  await expect(dialog).toHaveCount(0);
  expect(changes()).toHaveLength(0);

  // Yes: staged, and the orange bar shows it at once.
  await send.click();
  await dialog.locator(".rv-sure-yes").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("200 OK");
  await expect(tryIt.locator(".rv-try-why")).toHaveText("Staged: it waits in the orange bar at the top until you press Apply.");
  await expect(root.locator(".rv-cbar-count")).toHaveText("· 1 change");
  expect(changes()).toHaveLength(1);
  const headers = await changes()[0]?.allHeaders();
  expect(headers?.["authorization"]).toBeUndefined();
  expect(headers?.["x-api-key"]).toBeUndefined();
  expect(headers?.["cookie"]).toContain("runvil-gateway-session=");
  expect(JSON.parse(changes()[0]?.postData() ?? "null")).toEqual({ log_level: "debug" });
  expect(new URL(changes()[0]?.url() ?? "").searchParams.get("revision")).not.toBeNull();

  // A dry run sends at once, with no question (the revision read again first: the change above moved it).
  const revision = tryIt.locator('.rv-try-input[data-id="query:revision"]');
  const old = await revision.inputValue();
  await tryIt.locator(".rv-try-link", { hasText: "Read again" }).click();
  await expect(revision).not.toHaveValue(old);
  await tryIt.locator('[data-id="query:dry_run"]').check();
  await expect(send).toHaveText("Send (dry run: changes nothing)");
  await send.click();
  await expect(dialog).toHaveCount(0);
  await expect(tryIt.locator(".rv-try-why")).toHaveText("Dry run: nothing was changed. This is what the review would show.");
  expect(changes()).toHaveLength(2);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_try_it_a_bad_value_gives_422_and_a_change_elsewhere_412_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const tryIt = await settingsChange(root);
  const yes = async () => {
    await tryIt.locator(".rv-try-send").click();
    await root.locator(".rv-sure-yes").click();
  };
  // A bad value: 422, with what to fix; nothing staged.
  await tryIt.locator(".rv-try-body-box").fill('{"log_level": "loud"}');
  await yes();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("422 Unprocessable Content");
  await expect(tryIt.locator(".rv-try-why")).toContainText("log_level");
  await expect(root.locator(".rv-cbar")).toHaveCount(0);

  // A change made elsewhere first: 412, and Read again brings the new revision.
  const before = await tryIt.locator('.rv-try-input[data-id="query:revision"]').inputValue();
  const dirty = (await outside(gateway, "GET", "/admin/config-dirty")) as { revision: string };
  expect(dirty.revision).toBe(before);
  await outside(gateway, "PATCH", `/admin/settings/server?revision=${dirty.revision}`, { max_request_mb: 64 });
  await tryIt.locator(".rv-try-body-box").fill('{"log_level": "debug"}');
  await yes();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("412 Precondition Failed");
  await expect(tryIt.locator(".rv-try-why")).toContainText("changed the settings after this page read them");
  await tryIt.locator(".rv-try-why .rv-try-link").click();
  await expect(tryIt.locator('.rv-try-input[data-id="query:revision"]')).not.toHaveValue(before);
  await yes();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("200 OK");
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_s2_12_try_it_apply_asks_in_red_and_a_typed_key_is_never_sent_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const sent: string[] = [];
  page.on("request", (request) => sent.push(`${request.method()} ${new URL(request.url()).pathname}`));
  // Apply: the red question; Cancel sends nothing.
  const apply = await openRoute(root, "POST /admin/config-apply", "apply_staged_config");
  await apply.locator(".rv-try-open").click();
  await apply.locator(".rv-try-send").click();
  const dialog = root.locator('.rv-sure[role="dialog"]');
  await expect(dialog.locator(".rv-sure-what")).toHaveClass(/rv-sure-danger/);
  await expect(dialog.locator(".rv-sure-yes")).toHaveText("Yes, apply now");
  await expect(dialog.locator(".rv-sure-yes")).toHaveClass(/rv-sure-red/);
  await dialog.locator(".rv-sure-cancel").click();
  await expect(dialog).toHaveCount(0);

  // A key typed in a body: not sent, with or without a dry run.
  const endpoint = await openRoute(root, "PATCH /admin/endpoints/{id}", "update_endpoint");
  await endpoint.locator(".rv-try-open").click();
  const tryIt = endpoint.locator(".rv-try");
  await expect(tryIt.locator(".rv-try-body-box")).toHaveValue(/"X-Team": "\*\*\*"/);
  await tryIt.locator(".rv-try-body-box").fill('{"api_key": "sk-typed-in-a-test-0123"}');
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-line")).toHaveText(
    'Not sent: /api_key looks like a key. Keys are never typed here: leave it as "***" to keep the current key, or change keys elsewhere on this page.',
  );
  await expect(dialog).toHaveCount(0);
  await tryIt.locator('[data-id="query:dry_run"]').check();
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-line")).toContainText("Not sent: /api_key looks like a key.");
  // Other spellings of a key, and values under other header names, are refused too.
  await tryIt.locator(".rv-try-body-box").fill('{"apiKey": "sk-typed-in-a-test-0123"}');
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-line")).toContainText("Not sent: /apiKey looks like a key.");
  await tryIt.locator(".rv-try-body-box").fill('{"extra_headers": {"X-Team": "typed"}}');
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-line")).toContainText("Not sent: /extra_headers/X-Team looks like a key.");
  // Back to the example: the line goes.
  await tryIt.locator(".rv-try-link", { hasText: "Back to the example" }).click();
  await expect(tryIt.locator(".rv-try-line")).toHaveCount(0);
  expect(sent.filter((line) => line.startsWith("POST /admin/config-apply") || line.startsWith("PATCH /admin/endpoints"))).toEqual([]);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_try_it_posts_that_change_no_settings_ask_lightly_and_chats_are_sent_whole_in_a_browser", async ({ page, gateway }) => {
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const sent: Request[] = [];
  page.on("request", (request) => sent.push(request));
  const posted = (path: string) => sent.filter((request) => request.method() === "POST" && new URL(request.url()).pathname === path);
  const dialog = root.locator('.rv-sure[role="dialog"]');

  // A web search: the lighter question, no red; Cancel sends nothing to Brave.
  const search = await openRoute(root, "POST /v1/tools/web_search", "web_search");
  await expect(search.locator(".rv-try-hint")).toHaveText("Sends a real request that changes no settings; you are asked first.");
  await search.locator(".rv-try-open").click();
  await expect(search.locator(".rv-try-body-box")).toHaveValue(/"query"/);
  await expect(search.locator(".rv-try-send")).toHaveText("Send…");
  await search.locator(".rv-try-send").click();
  await expect(dialog.locator(".rv-sure-what")).toHaveText("This changes no settings, but it sends your search to Brave Search. Brave may charge for it.");
  await expect(dialog.locator(".rv-sure-what")).not.toHaveClass(/rv-sure-danger/);
  await expect(dialog.locator(".rv-sure-yes")).toHaveText("Yes, send it");
  await expect(dialog.locator(".rv-sure-yes")).not.toHaveClass(/rv-sure-red/);
  await expect(dialog.locator(".rv-sure-cancel")).toBeFocused();
  await dialog.locator(".rv-sure-cancel").click();
  await expect(dialog).toHaveCount(0);
  expect(posted("/v1/tools/web_search")).toEqual([]);

  // A chat: the lighter question with the provider's warning; Cancel sends nothing.
  const chat = await openRoute(root, "POST /v1/chat/completions", "create_chat_completion");
  await chat.locator(".rv-try-open").click();
  const tryIt = chat.locator(".rv-try");
  const body = tryIt.locator(".rv-try-body-box");
  await expect(body).toHaveValue(/"stream": false/);
  await tryIt.locator(".rv-try-send").click();
  await expect(dialog.locator(".rv-sure-what")).toContainText("This changes no settings, but it runs the model");
  await expect(dialog.locator(".rv-sure-what")).toContainText("For an online model, the provider may charge for it.");
  await expect(dialog.locator(".rv-sure-yes")).not.toHaveClass(/rv-sure-red/);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);

  // "stream": true is never sent, nor asked about.
  await body.fill('{"model": "nope", "messages": [{"role": "user", "content": "Say hello."}], "stream": true}');
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-line")).toHaveText("Chats are sent whole here: set stream to false.");
  await expect(dialog).toHaveCount(0);
  expect(posted("/v1/chat/completions")).toEqual([]);

  // No stream: "stream": false is added, shown in the exact request and sent so. A model the
  // Gateway does not have gets its 404 (no model runs, no provider is asked).
  await body.fill('{"model": "nope", "messages": [{"role": "user", "content": "Say hello."}]}');
  await tryIt.locator(".rv-try-send").click();
  await expect(dialog.locator(".rv-sure-request")).toContainText('"stream": false');
  await dialog.locator(".rv-sure-yes").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("404 Not Found");
  await expect(tryIt.locator(".rv-try-why")).toContainText("nope");
  expect(posted("/v1/chat/completions")).toHaveLength(1);
  expect(JSON.parse(posted("/v1/chat/completions")[0]?.postData() ?? "null")).toEqual({
    model: "nope",
    messages: [{ role: "user", content: "Say hello." }],
    stream: false,
  });
  const headers = await posted("/v1/chat/completions")[0]?.allHeaders();
  expect(headers?.["authorization"]).toBeUndefined();
  expect(headers?.["x-api-key"]).toBeUndefined();
  // Nothing changed: no orange bar, no red notice.
  await expect(root.locator(".rv-cbar")).toHaveCount(0);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(posted("/v1/tools/web_search")).toEqual([]);
  expect(pageErrors(opened)).toEqual([]);
});
