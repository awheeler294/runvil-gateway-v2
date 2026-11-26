// Connecting a provider on the page, end to end (milestone 16.8, feature
// 34a part f; S-20.20, S-20.21, S-16.27, S-16.32, S-2.9, S-20.29): the real
// Gateway and the fake OpenAI-style provider (gateway.ts, `FakeProvider`).
// Remote in the left menu, "＋ Add a model", the provider from the cloud
// model sheet (which the fake provider serves to the Gateway), a ticked
// model, a typed test key, Connect, Apply in the orange bar; then, from the
// test itself, the model is in the Gateway's `/v1/models`, a chat to it
// gets the fake provider's answer, and the fake provider got the typed key.
//
// The fake provider is on this computer, and S-16.24 refuses such an
// address from a route unless that connection's address is already in
// gateway.toml, written by hand. So the harness writes the connection's
// address (no key, no models) into gateway.toml once the Gateway is live,
// as an owner writes a local server's by hand (`browser-gateway
// --fake-provider`; the conductor's OK, 2026-11-26). The Gateway does not
// read the file again by itself, so the connection is not in effect and
// the page still asks for its key, as for any provider not yet connected.

import { basename, join } from "node:path";

import type { Page } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { FAKE_REPLY, type FakeProvider, type TestGateway, filesHolding, providerRequests } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser } from "./harness/open.ts";

/** The typed test key, looked for everywhere it must never be. */
const KEY = "fk_test_key_end_to_end_4Rw8";

/** The provider's name in the sheet, the connection's id. */
const PROVIDER = "fakeai";

/** The model as the Gateway names it once added (S-16.27 step 4). */
const MODEL = "fakeai/fake-chat-1";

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

/** Checks the key is nowhere in the page, its storage or the addresses it called (S-20.29). */
async function keyNowhere(page: Page, opened: Opened, calls: readonly Call[], logged: readonly string[]): Promise<void> {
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
  expect(shown.filter((text) => text.includes(KEY)), "never in the page").toEqual([]);
  expect(logged.filter((text) => text.includes(KEY)), "never in the console").toEqual([]);
  expect(calls.filter((call) => call.url.includes(KEY)), "never in an address").toEqual([]);
  const withKey = calls.filter((call) => call.body?.includes(KEY) === true);
  expect(withKey.map((call) => `${call.method} ${new URL(call.url).pathname}`), "only in the connect's body").toEqual([
    `POST /admin/endpoints/${PROVIDER}`,
  ]);
  const kept = await opened.frame().evaluate(async () => [localStorage.length, sessionStorage.length, (await indexedDB.databases()).length]);
  expect(kept, "nothing kept in the browser's storage").toEqual([0, 0, 0]);
  const cookies = await page.context().cookies();
  expect(cookies.filter((cookie) => cookie.value.includes(KEY)), "nor in a cookie").toEqual([]);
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
