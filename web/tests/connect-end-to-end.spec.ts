// Connecting a provider on the page, end to end (milestone 16.8, feature
// 34a part f; S-20.20, S-20.21, S-16.27, S-16.32, S-2.9, S-20.29): the real
// Gateway and the fake OpenAI-style provider (gateway.ts, `FakeProvider`).
// Remote in the left menu, "＋ Add a model", the provider from the cloud
// model sheet (which the fake provider serves to the Gateway), a ticked
// model, a typed test key, Connect, Apply in the orange bar; then, from the
// test itself, the model is in the Gateway's `/v1/models`, a chat to it
// gets the fake provider's answer, and the fake provider got the typed key.
// Then the same for Anthropic (milestone 16.13, feature 29a part 29a-2;
// decision 477): connected with its key and models only, no address, so
// the Gateway keeps the connection's own address in Anthropic's format;
// a streamed chat gets the fake Anthropic's answer, translated. Then the
// same for Google Gemini in Google's own format (milestone 21.3, decision
// 627): the sheet's OpenAI-style address is not sent.
//
// The fake provider is on this computer, and S-16.24 refuses such an
// address from a route unless that connection's address is already in
// gateway.toml, written by hand. So the harness writes the connection's
// address (no key, no models) into gateway.toml once the Gateway is live,
// as an owner writes a local server's by hand (`browser-gateway
// --fake-provider`; the conductor's OK, 2026-11-26), for every provider. The Gateway does not
// read the file again by itself, so the connection is not in effect and
// the page still asks for its key, as for any provider not yet connected.

import { basename, join } from "node:path";

import type { Page } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { FAKE_ANTHROPIC_REPLY, FAKE_GEMINI_REPLY, FAKE_REPLY, type FakeProvider, type TestGateway, filesHolding, providerRequests } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser } from "./harness/open.ts";

/** The typed test key, looked for everywhere it must never be. */
const KEY = "fk_test_key_end_to_end_4Rw8";

/** The provider's name in the sheet, the connection's id. */
const PROVIDER = "fakeai";

/** The model as the Gateway names it once added (S-16.27 step 4). */
const MODEL = "fakeai/fake-chat-1";

/** The key typed for Anthropic. */
const ANTHROPIC_KEY = "sk-ant-test-key-end-to-end-9Lp3";

/** Anthropic's model as the Gateway names it once added. */
const ANTHROPIC_MODEL = "anthropic/claude-test-1";

/** The key typed for Google Gemini. */
const GEMINI_KEY = "AIza-test-key-end-to-end-5Tn8";

/** Gemini's model as the Gateway names it once added. */
const GEMINI_MODEL = "gemini/gemini-test-1";

/** How long the cloud model sheet may take to arrive from the fake provider. */
const SHEET_WAIT_MS = 30_000;

const rows = (root: Root) => root.locator(".rv-prov-row");
const panel = (root: Root) => root.locator(".rv-prov-details");
const models = (root: Root) => panel(root).locator(".rv-prov-mrow");
const keyBox = (root: Root) => panel(root).locator(".rv-prov-keyfield");
const keyInput = (root: Root) => panel(root).locator(".rv-prov-kf-input");

/** One call the page made. */
interface Call {
  readonly method: string;
  readonly url: string;
  readonly body: string | null;
}

/** Records every call the page makes. */
function recordCalls(page: Page): Call[] {
  const calls: Call[] = [];
  page.on("request", (request) => calls.push({ method: request.method(), url: request.url(), body: request.postData() }));
  return calls;
}

/** The fake provider, which this test's Gateway must have. */
function providerOf(gateway: TestGateway): FakeProvider {
  if (gateway.provider === undefined) {
    throw new Error("the Gateway was started without the fake provider");
  }
  return gateway.provider;
}

/** A call to the Gateway from the test itself, with its key. */
async function program(gateway: TestGateway, method: string, path: string, body?: unknown): Promise<{ status: number; json: Record<string, unknown> }> {
  const init: RequestInit = { method, headers: { authorization: `Bearer ${gateway.apiKey}`, "content-type": "application/json" } };
  if (body !== undefined) {
    init.body = JSON.stringify(body);
  }
  const answer = await fetch(`${gateway.origin}${path}`, init);
  return { status: answer.status, json: (await answer.json()) as Record<string, unknown> };
}

/** Checks `key` is nowhere in the page, its storage or the addresses it called, but the connect of `id` (S-20.29). */
async function keyNowhere(page: Page, opened: Opened, calls: readonly Call[], logged: readonly string[], key = KEY, id = PROVIDER): Promise<void> {
  const shown = await opened.frame().evaluate(() => {
    const found = [document.body.innerText, document.cookie];
    for (const element of Array.from(document.querySelectorAll("*"))) {
      for (const attribute of Array.from(element.attributes)) {
        found.push(attribute.value);
      }
      if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) {
        found.push(element.value);
      }
    }
    return found;
  });
  expect(shown.filter((text) => text.includes(key)), "never in the page").toEqual([]);
  expect(logged.filter((text) => text.includes(key)), "never in the console").toEqual([]);
  expect(calls.filter((call) => call.url.includes(key)), "never in an address").toEqual([]);
  const withKey = calls.filter((call) => call.body?.includes(key) === true);
  expect(withKey.map((call) => `${call.method} ${new URL(call.url).pathname}`), "only in the connect's body").toEqual([
    `POST /admin/endpoints/${id}`,
  ]);
  const kept = await opened.frame().evaluate(async () => [localStorage.length, sessionStorage.length, (await indexedDB.databases()).length]);
  expect(kept, "nothing kept in the browser's storage").toEqual([0, 0, 0]);
  const cookies = await page.context().cookies();
  expect(cookies.filter((cookie) => cookie.value.includes(key)), "nor in a cookie").toEqual([]);
}

test("s20_20_s20_21_s16_27_s16_32_a_provider_connected_on_the_page_and_applied_is_listed_and_answers_a_chat", async ({ page, providerGateway }) => {
  const gateway = providerGateway;
  const provider = providerOf(gateway);
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const calls = recordCalls(page);
  const opened = await inBrowser(page, gateway);
  const { root } = opened;

  // Remote in the left menu: nothing connected yet (the address written by hand is not in effect).
  await root.locator(".rv-rail-item", { hasText: "Remote" }).click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Remote");
  await expect(root.locator(".rv-remote-empty")).toHaveText("No connections yet.");

  // "＋ Add a model": the providers of the sheet the Gateway downloaded from the fake provider.
  await root.locator(".rv-remote-add").click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Add a model");
  const row = rows(root).filter({ hasText: "Fake AI" });
  await expect(row).toBeVisible({ timeout: SHEET_WAIT_MS });
  await row.locator("button").click();

  // Tick the model, "＋ Add selected": not connected, so the key box opens.
  await models(root).filter({ hasText: "Fake Chat 1" }).locator("input").check();
  await expect(models(root).filter({ hasText: "Fake Chat 1" })).toContainText("131K ctx");
  await panel(root).locator(".rv-prov-add").click();
  await expect(keyBox(root).locator(".rv-prov-kf-label")).toHaveText("Fake AI API key");
  await keyInput(root).fill(KEY);
  await keyBox(root).locator(".rv-prov-connect").click();

  // Staged: the box closes, the orange bar counts it, nothing in effect before Apply.
  await expect(keyBox(root)).toHaveCount(0);
  await expect(root.locator(".rv-cbar")).toBeVisible();
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveCount(0);
  const before = await program(gateway, "GET", "/v1/models");
  expect((before.json["data"] as { id: string }[]).map((one) => one.id)).not.toContain(MODEL);

  // Apply in the orange bar: "Settings applied", then "✓ Key set" and "✓ Added".
  await root.locator(".rv-cbar-apply").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  await expect(root.locator(".rv-notice.rv-error")).toHaveCount(0);
  await expect(root.locator(".rv-cbar")).toBeHidden();
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveText("✓ Key set");
  await expect(models(root).filter({ hasText: "Fake Chat 1" }).locator(".rv-prov-added")).toHaveText("✓ Added");

  // "← Back": the model is on the Remote page, with its connection's key set.
  await root.locator(".rv-back").click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Remote");
  const listed = root.locator(".rv-remote-model", { hasText: MODEL });
  await expect(listed.locator(".rv-remote-sub")).toHaveText(`${PROVIDER} · key set`);

  // From the test: the model is in /v1/models and a chat to it gets the fake provider's answer.
  const after = await program(gateway, "GET", "/v1/models");
  expect(after.status).toBe(200);
  expect((after.json["data"] as { id: string }[]).map((one) => one.id)).toContain(MODEL);
  const chat = await program(gateway, "POST", "/v1/chat/completions", { model: MODEL, messages: [{ role: "user", content: "Hello?" }] });
  expect(chat.status).toBe(200);
  const choices = chat.json["choices"] as { message: { content: string } }[];
  expect(choices[0]?.message.content).toBe(FAKE_REPLY);

  // The fake provider got the chat with the typed key, and the key went nowhere else.
  const chats = providerRequests(provider).filter((one) => one.method === "POST" && one.target.endsWith("/chat/completions"));
  expect(chats.map((one) => one.headers["authorization"])).toEqual([`Bearer ${KEY}`]);
  expect(JSON.parse(chats[0]?.body ?? "null")).toMatchObject({ model: "fake-chat-1" });
  await keyNowhere(page, opened, calls, logged);

  // The Gateway keeps the key encrypted (S-2.13): in none of its files in plain text (only the fake
  // provider's own record of what it got holds it), and never shown by GET /admin/config (S-2.12).
  const record = join(provider.root, "requests.jsonl");
  const scanned = filesHolding(gateway.root, KEY, [record]);
  expect(scanned.holding, "never in the Gateway's files in plain text").toEqual([]);
  // Only the Gateway's own instance lock is held locked while it runs, and it holds no key.
  expect(scanned.locked.map((path) => basename(path)), "every other file was read").toEqual(["gateway.instance.lock"]);
  const config = await fetch(`${gateway.origin}/admin/config`, { headers: { authorization: `Bearer ${gateway.apiKey}` } });
  expect(config.status).toBe(200);
  expect(await config.text(), "never shown by GET /admin/config").not.toContain(KEY);

  // Chrome's own line for each 503 while the sheet was still downloading is not the page's.
  expect(opened.errors.filter((error) => !error.includes("Failed to load resource"))).toEqual([]);
});

/** A streamed chat to `model` from the test itself: the joined `content` pieces, and whether `[DONE]` came. */
async function streamed(gateway: TestGateway, model: string): Promise<{ status: number; text: string; done: boolean }> {
  const answer = await fetch(`${gateway.origin}/v1/chat/completions`, {
    method: "POST",
    headers: { authorization: `Bearer ${gateway.apiKey}`, "content-type": "application/json" },
    body: JSON.stringify({ model, stream: true, messages: [{ role: "user", content: "Hello?" }] }),
  });
  let text = "";
  let done = false;
  for (const line of (await answer.text()).split("\n")) {
    const data = line.startsWith("data: ") ? line.slice("data: ".length).trim() : null;
    if (data === "[DONE]") {
      done = true;
    } else if (data !== null && data !== "") {
      const chunk = JSON.parse(data) as { choices?: { delta?: { content?: string | null } }[] };
      text += chunk.choices?.[0]?.delta?.content ?? "";
    }
  }
  return { status: answer.status, text, done };
}

test("s20_19_s20_20_s16_27_s16_25_anthropic_connected_on_the_page_answers_a_streamed_chat_in_its_own_format", async ({ page, providerGateway }) => {
  const gateway = providerGateway;
  const provider = providerOf(gateway);
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const calls = recordCalls(page);
  const opened = await inBrowser(page, gateway);
  const { root } = opened;

  // Remote, "＋ Add a model", Anthropic: offered (16.13), two letters (decision 478).
  await root.locator(".rv-rail-item", { hasText: "Remote" }).click();
  await root.locator(".rv-remote-add").click();
  const row = rows(root).filter({ hasText: "Anthropic" });
  await expect(row).toBeVisible({ timeout: SHEET_WAIT_MS });
  await expect(row.locator(".rv-prov-letters")).toHaveText("AN");
  await row.locator("button").click();

  // Tick the model, "＋ Add selected": no OpenAI-compatible refusal, the key box opens.
  await models(root).filter({ hasText: "Claude Test 1" }).locator("input").check();
  await expect(models(root).filter({ hasText: "Claude Test 1" })).toContainText("200K ctx");
  await panel(root).locator(".rv-prov-add").click();
  await expect(panel(root).locator(".rv-prov-message")).toHaveCount(0);
  await expect(keyBox(root).locator(".rv-prov-kf-label")).toHaveText("Anthropic API key");
  await keyInput(root).fill(ANTHROPIC_KEY);
  await keyBox(root).locator(".rv-prov-connect").click();

  // Staged with the key and the model only: no address (decision 477, question 1).
  await expect(keyBox(root)).toHaveCount(0);
  await expect(root.locator(".rv-cbar")).toBeVisible();
  const connect = calls.find((call) => call.method === "POST" && new URL(call.url).pathname === "/admin/endpoints/anthropic");
  expect(JSON.parse(connect?.body ?? "null")).toEqual({ api_key: ANTHROPIC_KEY, models: ["claude-test-1"] });

  // Apply: "Settings applied", "✓ Key set", "✓ Added", and the model on the Remote page.
  await root.locator(".rv-cbar-apply").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  await expect(root.locator(".rv-notice.rv-error")).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveText("✓ Key set");
  await expect(models(root).filter({ hasText: "Claude Test 1" }).locator(".rv-prov-added")).toHaveText("✓ Added");
  await root.locator(".rv-back").click();
  await expect(root.locator(".rv-remote-model", { hasText: ANTHROPIC_MODEL }).locator(".rv-remote-sub")).toHaveText("anthropic · key set");

  // From the test: listed, and a streamed chat gets the fake Anthropic's answer, translated.
  const listed = await program(gateway, "GET", "/v1/models");
  expect((listed.json["data"] as { id: string }[]).map((one) => one.id)).toContain(ANTHROPIC_MODEL);
  const chat = await streamed(gateway, ANTHROPIC_MODEL);
  expect(chat).toEqual({ status: 200, text: FAKE_ANTHROPIC_REPLY, done: true });

  // The fake Anthropic got its own format with the typed key; the key went nowhere else.
  const sent = providerRequests(provider).filter((one) => one.method === "POST" && one.target.endsWith("/messages"));
  expect(sent.map((one) => [one.headers["x-api-key"], one.headers["anthropic-version"], one.headers["authorization"]])).toEqual([
    [ANTHROPIC_KEY, "2023-06-01", undefined],
  ]);
  expect(JSON.parse(sent[0]?.body ?? "null")).toMatchObject({ model: "claude-test-1", stream: true });
  await keyNowhere(page, opened, calls, logged, ANTHROPIC_KEY, "anthropic");
  const scanned = filesHolding(gateway.root, ANTHROPIC_KEY, [join(provider.root, "requests.jsonl")]);
  expect(scanned.holding, "never in the Gateway's files in plain text").toEqual([]);
  expect(opened.errors.filter((error) => !error.includes("Failed to load resource"))).toEqual([]);
});

test("s20_19_s20_20_s16_27_s16_25_google_gemini_connected_on_the_page_answers_a_streamed_chat_in_its_own_format", async ({ page, providerGateway }) => {
  const gateway = providerGateway;
  const provider = providerOf(gateway);
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const calls = recordCalls(page);
  const opened = await inBrowser(page, gateway);
  const { root } = opened;

  // Remote, "＋ Add a model", Google Gemini.
  await root.locator(".rv-rail-item", { hasText: "Remote" }).click();
  await root.locator(".rv-remote-add").click();
  const row = rows(root).filter({ hasText: "Google Gemini" });
  await expect(row).toBeVisible({ timeout: SHEET_WAIT_MS });
  await row.locator("button").click();

  // Tick the model, "＋ Add selected", the key box, Connect.
  await models(root).filter({ hasText: "Gemini Test 1" }).locator("input").check();
  await panel(root).locator(".rv-prov-add").click();
  await expect(panel(root).locator(".rv-prov-message")).toHaveCount(0);
  await expect(keyBox(root).locator(".rv-prov-kf-label")).toHaveText("Google Gemini API key");
  await keyInput(root).fill(GEMINI_KEY);
  await keyBox(root).locator(".rv-prov-connect").click();

  // Staged with the key and the model only: not the sheet's OpenAI-style address (decision 627).
  await expect(keyBox(root)).toHaveCount(0);
  await expect(root.locator(".rv-cbar")).toBeVisible();
  const connect = calls.find((call) => call.method === "POST" && new URL(call.url).pathname === "/admin/endpoints/gemini");
  expect(JSON.parse(connect?.body ?? "null")).toEqual({ api_key: GEMINI_KEY, models: ["gemini-test-1"] });

  // Apply: "Settings applied", "✓ Key set", "✓ Added", and the model on the Remote page.
  await root.locator(".rv-cbar-apply").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  await expect(root.locator(".rv-notice.rv-error")).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveText("✓ Key set");
  await expect(models(root).filter({ hasText: "Gemini Test 1" }).locator(".rv-prov-added")).toHaveText("✓ Added");
  await root.locator(".rv-back").click();
  await expect(root.locator(".rv-remote-model", { hasText: GEMINI_MODEL }).locator(".rv-remote-sub")).toHaveText("gemini · key set");

  // From the test: listed, and a streamed chat gets the fake Gemini's answer, translated.
  const listed = await program(gateway, "GET", "/v1/models");
  expect((listed.json["data"] as { id: string }[]).map((one) => one.id)).toContain(GEMINI_MODEL);
  const chat = await streamed(gateway, GEMINI_MODEL);
  expect(chat).toEqual({ status: 200, text: FAKE_GEMINI_REPLY, done: true });

  // The fake Gemini got Google's own format with the typed key only as `x-goog-api-key`; the key went nowhere else.
  const sent = providerRequests(provider).filter((one) => one.method === "POST" && one.target.includes("/models/"));
  expect(sent.map((one) => [one.target, one.headers["x-goog-api-key"], one.headers["authorization"]])).toEqual([
    ["/v1/models/gemini-test-1:streamGenerateContent?alt=sse", GEMINI_KEY, undefined],
  ]);
  await keyNowhere(page, opened, calls, logged, GEMINI_KEY, "gemini");
  const scanned = filesHolding(gateway.root, GEMINI_KEY, [join(provider.root, "requests.jsonl")]);
  expect(scanned.holding, "never in the Gateway's files in plain text").toEqual([]);
  expect(opened.errors.filter((error) => !error.includes("Failed to load resource"))).toEqual([]);
});
