// Settings > API Keys (named Secrets until decision 624; milestone 18.9,
// feature 35; S-20.23, S-20.21,
// S-20.29, S-17.8, S-16.27; the owner's approved sketch
// sketches/settings-secrets-security.html, decision 620), in a browser and
// in Workshop's panel: the rows (connections, the Hugging Face token, the
// web search key) with their chips, hints, "From the environment variable
// <NAME>", the HF_TOKEN lines, "＋ Add a key" listing the rows without a
// key, and the read-only .env list; a typed key in a masked text box with
// autofill off (decision 483), refused at once when blank or `***` (nothing
// sent), staged by Save into the changes bar (only `api_key` in the body,
// the revision in the address), the box emptied when the answer comes, and
// a refusal shown under the box. The typed key is never in the page, an
// address, the console or the browser's storage. The last test types a
// token into the real Gateway and checks its files, gateway.log included.

import { basename } from "node:path";

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { filesHolding } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** The typed key, looked for everywhere it must never be. */
const KEY = "gsk_test_secret_never_shown_8Pq2";

/** One call the page made. */
interface Call {
  readonly method: string;
  readonly path: string;
  readonly search: string;
  readonly body: string | null;
}

/** The faked routes. */
interface Fake {
  hf: Json;
  dirty: boolean;
  revision: number;
  /** Answers for the next stagings, in order; then 200. */
  answers: { status: number; body: Json }[];
  readonly calls: Call[];
  stagings(): Call[];
}

const ENDPOINTS: Json[] = [
  { id: "openai", protocol: "openai", base_url: "https://api.openai.com/v1", status: "set", hint: "sk-…a1b2", models: [{ name: "openai/gpt-x", upstream: "gpt-x" }] },
  { id: "groq", protocol: "openai", base_url: "https://api.groq.com/openai/v1", status: "missing", hint: null, models: [{ name: "groq/llama", upstream: "llama" }] },
  { id: "anthropic", protocol: "anthropic", base_url: "https://api.anthropic.com/v1", status: "reenter", hint: "sk-…9f0c", models: [] },
];

async function fakeGateway(page: Page, hf: Json): Promise<Fake> {
  const fake: Fake = {
    hf,
    dirty: false,
    revision: 1,
    answers: [],
    calls: [],
    stagings: () => fake.calls.filter((call) => call.method !== "GET"),
  };
  await page.route(
    (url) => /\/admin\/(endpoints(\/[^/]+)?|hf\/token|config|env|config-dirty|config-pending)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const method = request.method();
      fake.calls.push({ method, path, search: url.search, body: request.postData() });
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      const revision = `r${fake.revision}`;
      if (method === "GET" && path === "/admin/endpoints") {
        await json(200, { revision, supported: { openai: "openai", anthropic: "anthropic" }, endpoints: ENDPOINTS });
      } else if (method === "GET" && path === "/admin/hf/token") {
        await json(200, { ...fake.hf, revision });
      } else if (method === "GET" && path === "/admin/config") {
        const config = { endpoint: [{ id: "openai", api_key: "***" }, { id: "groq" }, { id: "anthropic", api_key: "${ANTHROPIC_KEY}" }], tools: { web_search: { api_key: "${BRAVE_API_KEY}" } } };
        await json(200, { revision, config, settings: { "tools.web_search.api_key": { status: "set", hint: "BSA…x41" } } });
      } else if (method === "GET" && path === "/admin/env") {
        await json(200, { variables: [{ name: "BRAVE_API_KEY", set: true, hint: "BSA…x41", used_by: ["tools.web_search.api_key"] }, { name: "OLD_TOKEN", set: false, hint: null, used_by: [] }] });
      } else if (method === "GET" && path === "/admin/config-dirty") {
        await json(200, { dirty: fake.dirty, files: [], sections: [], revision });
      } else if (method === "GET" && path === "/admin/config-pending") {
        await json(200, { pending: fake.dirty, config: null, changes: [], restart_required: false, file_changed_since_staged: false, revision });
      } else if (method !== "GET") {
        const answer = fake.answers.shift();
        if (answer !== undefined) {
          await json(answer.status, answer.body);
          return;
        }
        fake.dirty = true;
        fake.revision += 1;
        await json(200, { staged: ["gateway.toml.next"], revision: `r${fake.revision}` });
      } else {
        await json(404, { error: { message: "not faked", type: "invalid_request_error", code: "not_found" } });
      }
    },
  );
  return fake;
}

type Open = (hash: string) => Promise<Opened>;

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async (hash) => {
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate((wanted) => {
    window.location.hash = wanted;
  }, hash);
  return opened;
};

const row = (root: Root, name: string) => root.locator(".rv-sec-row").filter({ has: root.locator(".rv-sec-name", { hasText: new RegExp(`^${name}$`) }) });
const keyInput = (root: Root) => root.locator("input.rv-sec-box");
const boxError = (root: Root) => root.locator(".rv-sec-keybox .rv-sec-ferr");

/** Every place in the page a key could show: the text, every attribute and (`values`) every form value. */
function everyText(values: boolean): string[] {
  const found = [document.body.innerText, document.cookie];
  for (const element of Array.from(document.querySelectorAll("*"))) {
    for (const attribute of Array.from(element.attributes)) {
      found.push(attribute.value);
    }
    if (values && (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement)) {
      found.push(element.value);
    }
  }
  return found;
}

/** Checks the key is nowhere it must never be (S-20.29); `bodies`: the only calls whose body may hold it. */
async function keyNowhere(page: Page, opened: Opened, calls: readonly Call[], logged: readonly string[], bodies: (call: Call) => boolean): Promise<void> {
  const shown = await opened.frame().evaluate(everyText, true);
  expect(shown.filter((text) => text.includes(KEY)), "never in the page").toEqual([]);
  expect(logged.filter((text) => text.includes(KEY)), "never in the console").toEqual([]);
  expect(calls.filter((call) => `${call.path}${call.search}`.includes(KEY)), "never in an address").toEqual([]);
  expect(calls.filter((call) => call.body?.includes(KEY) === true).every(bodies), "only in the staging's body").toBe(true);
  const kept = await opened.frame().evaluate(async () => [localStorage.length, sessionStorage.length, (await indexedDB.databases()).length]);
  expect(kept, "nothing kept in the browser's storage").toEqual([0, 0, 0]);
  const cookies = await page.context().cookies();
  expect(cookies.filter((cookie) => cookie.value.includes(KEY)), "nor in a cookie").toEqual([]);
}

async function secretsScreen(page: Page, open: Open): Promise<void> {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const fake = await fakeGateway(page, { status: "set", hint: "hf_…7Kq2", source: "settings", stored: "set" });
  const opened = await open("#/settings/api-keys");
  const { root } = opened;

  // In Settings' side list after Engines, named API Keys (decision 624).
  await expect(root.locator(".rv-set-item")).toContainText(["System", "Gateway", "Engines", "API Keys"]);
  await expect(root.locator(".rv-set-item.rv-active")).toHaveText("API Keys");
  await expect(root.locator(".rv-sec-title")).toHaveText("API Keys");
  await expect(root.locator(".rv-sec-note").first()).toHaveText(
    "API keys for online providers and services. The Gateway keeps them encrypted and never shows them again.",
  );
  // The rows, their chips, hints and offers.
  await expect(root.locator(".rv-sec-name")).toHaveText(["openai", "groq", "anthropic", "Hugging Face token", "Web search key"]);
  await expect(row(root, "openai").locator(".rv-sec-chip")).toHaveText("Key set");
  await expect(row(root, "openai").locator(".rv-sec-sub")).toHaveText("sk-…a1b2");
  await expect(row(root, "openai").locator("button")).toHaveText(["Replace"]);
  await expect(row(root, "groq").locator(".rv-sec-chip")).toHaveText("No key");
  await expect(row(root, "groq").locator(".rv-sec-sub")).toHaveText("Serves groq/llama");
  await expect(row(root, "groq").locator("button")).toHaveText(["＋ Add key"]);
  await expect(row(root, "anthropic").locator(".rv-sec-chip")).toHaveText("Enter again");
  await expect(row(root, "anthropic").locator(".rv-sec-envnote")).toHaveText("From the environment variable ANTHROPIC_KEY");
  await expect(row(root, "Hugging Face token").locator("button")).toHaveText(["Replace", "Remove"]);
  await expect(row(root, "Web search key").locator(".rv-sec-envnote")).toHaveText("From the environment variable BRAVE_API_KEY");
  // The .env list, read only.
  await expect(root.locator(".rv-sec-env tr")).toHaveCount(3);
  await expect(root.locator(".rv-sec-env tr").nth(1).locator("td")).toHaveText(["BRAVE_API_KEY", "Yes", "BSA…x41", "tools.web_search.api_key"]);
  await expect(root.locator(".rv-sec-env tr").nth(2).locator("td")).toHaveText(["OLD_TOKEN", "No", "—", "Nothing"]);

  // "＋ Add a key" lists only the rows without a key.
  await root.locator(".rv-sec-add").click();
  await expect(root.locator(".rv-sec-pick")).toHaveText(["groq"]);
  await root.locator(".rv-sec-pick", { hasText: "groq" }).click();
  await expect(root.locator(".rv-sec-flabel")).toHaveText("New key for groq");
  // A masked text box with autofill off; no password field (decision 483).
  await expect(keyInput(root)).toBeFocused();
  await expect(keyInput(root)).toHaveAttribute("type", "text");
  await expect(keyInput(root)).toHaveAttribute("autocomplete", "off");
  expect(await keyInput(root).evaluate((box) => getComputedStyle(box).getPropertyValue("-webkit-text-security"))).toBe("disc");
  await expect(root.locator("input[type=password]")).toHaveCount(0);

  // Blank and `***` are refused at once, with nothing sent.
  await root.locator(".rv-sec-keybox button", { hasText: "Save" }).click();
  await expect(boxError(root)).toHaveText("Type or paste the key first.");
  await keyInput(root).fill("  ***  ");
  await root.locator(".rv-sec-keybox button", { hasText: "Save" }).click();
  await expect(boxError(root)).toHaveText("Type or paste the key first.");
  await expect(keyInput(root)).toHaveValue("");
  expect(fake.stagings()).toEqual([]);

  // A refusal is shown under the box, and the box is emptied.
  fake.answers.push({ status: 422, body: { error: { message: "The key is refused.", type: "invalid_request_error", code: "config_write_rejected", errors: [{ pointer: "/api_key", message: "The key is refused.", hint: null }] } } });
  await keyInput(root).fill(KEY);
  await root.locator(".rv-sec-keybox button", { hasText: "Save" }).click();
  await expect(boxError(root)).toHaveText("The key is refused.");
  await expect(keyInput(root)).toHaveValue("");

  // Save stages it: only `api_key` in the body, the revision in the address; the bar counts it.
  await keyInput(root).fill(KEY);
  await keyInput(root).press("Enter");
  await expect(row(root, "groq").locator(".rv-sec-chip")).toHaveText("Waiting for Apply");
  await expect(root.locator(".rv-sec-keybox")).toHaveCount(0);
  const staged = fake.stagings().filter((call) => call.method === "POST");
  expect(staged.map((call) => call.path)).toEqual(["/admin/endpoints/groq", "/admin/endpoints/groq"]);
  expect(JSON.parse(staged[1]?.body ?? "null")).toEqual({ api_key: KEY });
  expect(staged[1]?.search).toMatch(/^\?revision=r\d+$/);
  await expect(root.locator(".rv-cbar")).toBeVisible();

  await keyNowhere(page, opened, fake.calls, logged, (call) => call.method === "POST" && call.path === "/admin/endpoints/groq");
  expect(opened.errors.filter((error) => !error.includes("Failed to load resource"))).toEqual([]);
}

test("s20_23_s20_21_s20_29_secrets_rows_and_staging_a_key_in_a_browser", async ({ page, gateway }) => {
  await secretsScreen(page, (hash) => inBrowser(page, gateway, hash));
});

test("s20_23_s20_21_s20_29_secrets_rows_and_staging_a_key_in_workshops_panel", async ({ page, standIn }) => {
  await secretsScreen(page, panelOpen(page, standIn));
});

test("s20_23_s17_8_the_hf_token_lines_while_hf_token_decides", async ({ page, gateway }) => {
  const fake = await fakeGateway(page, { status: "set", hint: "hf_…Zp81", source: "environment", stored: "set" });
  const { root } = await inBrowser(page, gateway, "#/settings/api-keys");
  const hf = row(root, "Hugging Face token");
  await expect(hf.locator(".rv-sec-envnote")).toHaveText("Set by the environment variable HF_TOKEN");
  await expect(hf.locator(".rv-sec-kept")).toContainText("A saved token is kept but not used while HF_TOKEN is set");
  // No box is offered; Remove stages removing the saved one.
  await expect(hf.locator("button", { hasText: /Replace|Add key/ })).toHaveCount(0);
  await root.locator(".rv-sec-add").click();
  await expect(root.locator(".rv-sec-pick")).toHaveText(["groq"]);
  await hf.locator(".rv-sec-kept button", { hasText: "Remove" }).click();
  await expect.poll(() => fake.stagings().map((call) => `${call.method} ${call.path}`)).toEqual(["DELETE /admin/hf/token"]);
  expect(fake.stagings()[0]?.search).toMatch(/^\?revision=r\d+$/);
});

test("s20_23_d624_the_api_keys_side_list_item_heading_and_address", async ({ page, gateway }) => {
  // The owner's decision 624: only the name and the address change; the routes stay /admin/secrets's.
  await fakeGateway(page, { status: "set", hint: "hf_…7Kq2", source: "settings", stored: "set" });
  const opened = await inBrowser(page, gateway, "#/settings");
  const { root } = opened;
  const item = root.locator(".rv-set-item", { hasText: "API Keys" });
  await expect(item).toHaveAttribute("href", "#/settings/api-keys");
  await item.click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/settings/api-keys");
  await expect(root.locator(".rv-set-item.rv-active")).toHaveText("API Keys");
  await expect(root.locator(".rv-sec-title")).toHaveText("API Keys");
  await expect(root.locator(".rv-settings-nav")).not.toContainText("Secrets");
  // The old address is no longer a screen: as any unknown address, it opens the Local page (S-20.7; as decision 622 did).
  await opened.frame().evaluate(() => {
    window.location.hash = "#/settings/secrets";
  });
  await expect(root.locator(".rv-screen-name")).toHaveText("Local");
});

test("s20_23_s20_29_s2_13_a_token_typed_into_the_real_gateway_is_in_none_of_its_files", async ({ page, gateway }) => {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const opened = await inBrowser(page, gateway, "#/settings/api-keys");
  const { root } = opened;
  const hf = row(root, "Hugging Face token");
  await expect(hf.locator(".rv-sec-chip")).toHaveText("No key");
  await hf.locator("button", { hasText: "＋ Add key" }).click();
  await keyInput(root).fill(KEY);
  await root.locator(".rv-sec-keybox button", { hasText: "Save" }).click();
  await expect(hf.locator(".rv-sec-chip")).toHaveText("Waiting for Apply");
  await expect(root.locator(".rv-cbar")).toBeVisible();
  await expect(keyInput(root)).toHaveCount(0);
  const shown = await opened.frame().evaluate(everyText, true);
  expect(shown.filter((text) => text.includes(KEY)), "never in the page").toEqual([]);
  expect(logged.filter((text) => text.includes(KEY)), "never in the console").toEqual([]);
  const kept = await opened.frame().evaluate(async () => [localStorage.length, sessionStorage.length, (await indexedDB.databases()).length]);
  expect(kept, "nothing kept in the browser's storage").toEqual([0, 0, 0]);
  // In none of the Gateway's files in plain text, gateway.log included (S-2.13, S-21.28).
  const scanned = filesHolding(gateway.root, KEY);
  expect(scanned.holding, "never in the Gateway's files in plain text").toEqual([]);
  expect(scanned.locked.map((path) => basename(path)), "every other file was read").toEqual(["gateway.instance.lock"]);
  const config = await fetch(`${gateway.origin}/admin/hf/token`, { headers: { authorization: `Bearer ${gateway.apiKey}` } });
  expect(await config.text(), "never shown by GET /admin/hf/token").not.toContain(KEY);
  expect(opened.errors).toEqual([]);
});
