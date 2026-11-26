// Connecting, adding models and removing, in both modes (R-72; S-20.20,
// S-20.29, S-16.27, S-16.28, S-16.32, S-20.26, E-1.5; the owner's approved
// sketch sketches/remote-page-v2.html, parts 4 to 6, and decisions 452,
// 455 and 483): "＋ Add selected" opening the key box (a masked text box
// with autofill off, never a password field), "Enter a key to connect.",
// a 412 keeping the typed key with "The settings changed since you opened
// this…", a refusal under the key box with the box cleared, Connect
// staging (the box closes, the ticks clear, the bar counts it; "✓ Key set"
// and "✓ Added" only after Apply), a provider already staged getting only
// its models, a provider with no OpenAI-style address refused at once in
// the panel, Cancel, a refusal as a red notice, and Remove asking first
// then staging, on Add a model and on the Remote page's connection panel;
// Anthropic (16.13, decision 477) connected with its key and models only,
// no address, so the Gateway uses its own address and format.
// The typed key goes only into the call's body: never in an address, the
// page's text, an attribute, the console or the browser's storage. The
// test answers the routes itself (directly in a browser, through the
// stand-in Workshop in the panel); the page's timers run on Playwright's
// clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** The typed key, looked for everywhere it must never be. */
const KEY = "gsk_test_key_never_shown_7Qz9";

/** S-20.21's words after a 412. */
const STALE = "The settings changed since you opened this. Check your change and save again.";

const model = (id: string, more: Json = {}): Json => ({ id, display_name: id, kind: "chat", context_window: 131072, ...more });

const SHEET: Json = {
  generated_at: "2026-11-24T19:03:46Z",
  providers: {
    openai: { display_name: "OpenAI", tier: "prime", status: "ok", openai_base_url: "https://api.openai.com/v1", models: [model("gpt-5.2"), model("gpt-mini")] },
    groq: { display_name: "Groq", tier: "subprime", status: "ok", openai_base_url: "https://api.groq.com/openai/v1", models: [model("llama"), model("qwen")] },
    soniox: { display_name: "Soniox", tier: "niche", status: "ok", openai_base_url: null, models: [model("stt", { kind: "transcription" })] },
    anthropic: { display_name: "Anthropic", tier: "prime", status: "ok", openai_base_url: "https://api.anthropic.com/v1/", models: [model("claude-a"), model("claude-b")] },
  },
};

const OPENAI = { id: "openai", protocol: "openai", base_url: "https://api.openai.com/v1", status: "set", hint: "sk-…7f3a", models: [{ name: "openai/gpt-5.2", upstream: "gpt-5.2" }] };
const ANTHROPIC = { id: "anthropic", protocol: "anthropic", base_url: "https://api.anthropic.com/v1", status: "set", hint: "sk-…Qz9", models: [{ name: "anthropic/claude-b", upstream: "claude-b" }] };
const GROQ = { id: "groq", protocol: "openai", base_url: "https://api.groq.com/openai/v1", status: "set", hint: "gsk…Qz9", models: [{ name: "groq/llama", upstream: "llama" }] };

/** One call the page made. */
interface Call {
  readonly method: string;
  readonly path: string;
  readonly search: string;
  readonly body: string | null;
}

/** The faked routes. */
interface Fake {
  /** The connections in effect. */
  inEffect: Json[];
  /** What Apply puts in effect. */
  applied: Json[];
  /** The staged edit's connections, or `null` when nothing is staged. */
  staged: string[] | null;
  /** The review's rows. */
  rows: Json[];
  revision: number;
  /** Answers for the next stagings, in order; then 200. */
  answers: { status: number; body: Json }[];
  /** While set, a staging's answer waits for it (the call in flight). */
  gate: Promise<void> | null;
  readonly calls: Call[];
  stagings(): Call[];
}

const envelope = (status: number, code: string, message: string, pointer = ""): { status: number; body: Json } => ({
  status,
  body: { error: { message, type: "invalid_request_error", code, errors: [{ pointer, message, hint: null }] } },
});

async function fakeGateway(page: Page): Promise<Fake> {
  const fake: Fake = {
    inEffect: [OPENAI],
    applied: [OPENAI, GROQ],
    staged: null,
    rows: [],
    revision: 1,
    answers: [],
    gate: null,
    calls: [],
    stagings: () => fake.calls.filter((call) => call.method !== "GET" && call.path.startsWith("/admin/endpoints/")),
  };
  await page.route(
    // Only the routes this test answers; the title bar's own reads go on to the Gateway.
    (url) => /\/admin\/(endpoints(\/[^/]+)?|config|cloud-models|config-dirty|config-pending|config-apply)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const method = request.method();
      fake.calls.push({ method, path, search: url.search, body: request.postData() });
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      const revision = `r${fake.revision}`;
      const id = decodeURIComponent(path.slice("/admin/endpoints/".length));
      if (method === "GET" && path === "/admin/endpoints") {
        await json(200, { revision, supported: { anthropic: "anthropic", openai: "openai", groq: "openai" }, endpoints: fake.inEffect });
      } else if (method === "GET" && path === "/admin/config") {
        const models = fake.inEffect.flatMap((one) => (one["models"] as Json[]).map((x) => ({ ...x, kind: "chat", context: 131072, endpoints: [one["id"]] })));
        await json(200, { revision, settings: {}, config: { endpoint: fake.inEffect.map((one) => ({ id: one["id"] })), model: models } });
      } else if (method === "GET" && path === "/admin/cloud-models") {
        await json(200, SHEET);
      } else if (method === "GET" && path === "/admin/config-dirty") {
        await json(200, { dirty: fake.staged !== null, files: [], sections: [], revision });
      } else if (method === "GET" && path === "/admin/config-pending") {
        const config = fake.staged === null ? null : { endpoint: fake.staged.map((one) => ({ id: one })) };
        await json(200, { pending: fake.staged !== null, config, changes: fake.rows, restart_required: false, file_changed_since_staged: false, revision });
      } else if (method === "POST" && path === "/admin/config-apply") {
        fake.inEffect = fake.applied;
        fake.staged = null;
        fake.rows = [];
        fake.revision += 1;
        await json(200, { applied: true, reloaded: true, restart_required: false, revision: `r${fake.revision}` });
      } else if ((method === "POST" || method === "DELETE") && path.startsWith("/admin/endpoints/")) {
        if (fake.gate !== null) {
          await fake.gate;
        }
        const answer = fake.answers.shift();
        if (answer !== undefined) {
          await json(answer.status, answer.body);
          return;
        }
        const ids = fake.staged ?? fake.inEffect.map((one) => String(one["id"]));
        fake.staged = method === "POST" ? [...new Set([...ids, id])] : ids.filter((one) => one !== id);
        const body = JSON.parse(request.postData() ?? "{}") as { api_key?: string; models?: string[] };
        if (method === "DELETE") {
          fake.rows.push({ path: `endpoint.${id}`, running: {}, pending: null, applies: "apply" });
        } else {
          if (body.api_key !== undefined) {
            fake.rows.push({ path: `endpoint.${id}.api_key`, running: null, pending: "***", applies: "apply", secret: true });
          }
          for (const one of body.models ?? []) {
            fake.rows.push({ path: `model.${id}/${one}`, running: null, pending: "added", applies: "apply" });
          }
        }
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

const browserOpen = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => (hash) => inBrowser(page, gateway, hash);

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async (hash) => {
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate((wanted) => {
    window.location.hash = wanted;
  }, hash);
  return opened;
};

const rows = (root: Root) => root.locator(".rv-prov-row");
const panel = (root: Root) => root.locator(".rv-prov-details");
const models = (root: Root) => panel(root).locator(".rv-prov-mrow");
const keyBox = (root: Root) => panel(root).locator(".rv-prov-keyfield");
const keyInput = (root: Root) => panel(root).locator(".rv-prov-kf-input");
const redNotice = (root: Root) => root.locator(".rv-notice.rv-error .rv-notice-text");

/**
 * Every place in the page a key could show: the text, every attribute, and
 * (`values`) every form value; without them while the typed key is still
 * rightly in the key box (the call in flight, or after a 412).
 */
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

/** Checks the key is not in the page's text or attributes, while it is still in the box. */
async function keyOnlyInTheBox(opened: Opened): Promise<void> {
  const shown = await opened.frame().evaluate(everyText, false);
  expect(shown.filter((text) => text.includes(KEY)), "never in the page's text or attributes").toEqual([]);
}

/** Checks the key is nowhere it must never be (S-20.29). */
async function keyNowhere(page: Page, opened: Opened, fake: Fake, logged: readonly string[]): Promise<void> {
  const shown = await opened.frame().evaluate(everyText, true);
  expect(shown.filter((text) => text.includes(KEY)), "never in the page").toEqual([]);
  expect(logged.filter((text) => text.includes(KEY)), "never in the console").toEqual([]);
  expect(fake.calls.filter((call) => `${call.path}${call.search}`.includes(KEY)), "never in an address").toEqual([]);
  const withKey = fake.calls.filter((call) => call.body?.includes(KEY) === true);
  expect(withKey.every((call) => call.method === "POST" && call.path === "/admin/endpoints/groq"), "only in the connect's body").toBe(true);
  const kept = await opened.frame().evaluate(async () => [
    localStorage.length,
    sessionStorage.length,
    (await indexedDB.databases()).length,
  ]);
  expect(kept, "nothing kept in the browser's storage").toEqual([0, 0, 0]);
  const cookies = await page.context().cookies();
  expect(cookies.filter((cookie) => cookie.value.includes(KEY)), "nor in a cookie").toEqual([]);
}

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

async function connecting(page: Page, open: Open): Promise<void> {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open("#/providers");
  const { root } = opened;

  // Groq is not connected: "＋ Add selected" opens the key box in place of the models.
  await rows(root).filter({ hasText: "Groq" }).locator("button").click();
  await expect(panel(root).locator(".rv-prov-add")).toBeDisabled();
  await models(root).nth(0).locator("input").check();
  await expect(panel(root).locator(".rv-prov-add")).toHaveText("＋ Add selected (1 of 2)");
  await panel(root).locator(".rv-prov-add").click();
  await expect(keyBox(root).locator(".rv-prov-kf-label")).toHaveText("Groq API key");
  await expect(keyInput(root)).toHaveAttribute("placeholder", "Paste your Groq API key");
  await expect(keyBox(root).locator(".rv-prov-kf-note")).toHaveText("The key is kept by the Gateway, encrypted, and never shown again.");
  await expect(keyBox(root).locator("button")).toHaveText(["Connect", "Cancel"]);
  await expect(models(root)).toHaveCount(0);
  await expect(keyInput(root)).toBeFocused();
  // A masked text box with autofill off; no password field anywhere (decision 483).
  await expect(keyInput(root)).toHaveAttribute("type", "text");
  await expect(keyInput(root)).toHaveAttribute("autocomplete", "off");
  expect(await keyInput(root).evaluate((box) => getComputedStyle(box).getPropertyValue("-webkit-text-security"))).toBe("disc");
  await expect(root.locator("input[type=password]")).toHaveCount(0);

  // An empty box: S-20.20's words, nothing sent.
  await keyBox(root).locator(".rv-prov-connect").click();
  await expect(keyBox(root).locator(".rv-prov-kf-err")).toHaveText("Enter a key to connect.");
  expect(fake.stagings()).toEqual([]);

  // A 412: the typed key stays in the box, with the words; the connections are read again.
  const reads = fake.calls.filter((call) => call.path === "/admin/endpoints").length;
  fake.answers.push(envelope(412, "config_revision_stale", "the settings changed"));
  await keyInput(root).fill(KEY);
  await keyBox(root).locator(".rv-prov-connect").click();
  await expect(keyBox(root).locator(".rv-prov-kf-err")).toHaveText(STALE);
  await expect(keyInput(root)).toHaveValue(KEY);
  await keyOnlyInTheBox(opened);
  await expect.poll(() => fake.calls.filter((call) => call.path === "/admin/endpoints").length).toBeGreaterThan(reads);

  // A refusal (E-1.5's envelope) shows under the box, which is cleared; nothing staged.
  fake.answers.push(envelope(400, "malformed_request", "an API key is needed to connect this provider", "/api_key"));
  await keyBox(root).locator(".rv-prov-connect").click();
  await expect(keyBox(root).locator(".rv-prov-kf-err")).toHaveText("an API key is needed to connect this provider");
  await expect(keyInput(root)).toHaveValue("");
  await expect(root.locator(".rv-cbar")).toBeHidden();
  await keyNowhere(page, opened, fake, logged);

  // Connect stages: the box closes, the ticks clear, the bar counts it; nothing "✓" before Apply.
  // While the call is in flight, the key is only in the box (and the call's body).
  let release: () => void = () => undefined;
  fake.gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  const stagedBefore = fake.stagings().length;
  await keyInput(root).fill(KEY);
  await keyInput(root).press("Enter");
  await expect.poll(() => fake.stagings().length).toBe(stagedBefore + 1);
  await expect(keyBox(root).locator(".rv-prov-connect")).toBeDisabled();
  await keyOnlyInTheBox(opened);
  fake.gate = null;
  release();
  await expect(keyBox(root)).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-add")).toHaveText("＋ Add selected (0 of 2)");
  await expect(root.locator(".rv-cbar-count")).toHaveText("· 2 changes");
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-added")).toHaveCount(0);
  const connect = fake.stagings().at(-1);
  expect(connect?.method).toBe("POST");
  expect(connect?.search).toMatch(/^\?revision=r\d+$/);
  expect(JSON.parse(connect?.body ?? "null")).toEqual({ base_url: "https://api.groq.com/openai/v1", api_key: KEY, models: ["llama"] });
  await keyNowhere(page, opened, fake, logged);
  // The bar's Review shows the key only as "(new key)".
  await root.locator(".rv-cbar-review").click();
  await expect(root.locator(".rv-review-row .rv-review-after")).toHaveText(["(new key)", "added"]);
  await keyNowhere(page, opened, fake, logged);
  await root.locator(".rv-cbar-review").click();
  await expect(redNotice(root)).toHaveCount(0);

  // Staged but not applied: the next "＋ Add selected" sends only the models (decision 452).
  await models(root).nth(1).locator("input").check();
  await panel(root).locator(".rv-prov-add").click();
  await expect(root.locator(".rv-cbar-count")).toHaveText("· 3 changes");
  expect(JSON.parse(fake.stagings().at(-1)?.body ?? "null")).toEqual({ models: ["qwen"] });
  await expect(keyBox(root)).toHaveCount(0);

  // After Apply: "✓ Key set" and "✓ Added".
  await root.locator(".rv-cbar-apply").click();
  await expect(redNotice(root)).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveText("✓ Key set");
  await expect(models(root).nth(0).locator(".rv-prov-added")).toHaveText("✓ Added");

  // No OpenAI-style address: refused at once in the panel, no key asked (S-16.32).
  await rows(root).filter({ hasText: "Soniox" }).locator("button").click();
  await models(root).nth(0).locator("input").check();
  await panel(root).locator(".rv-prov-add").click();
  await expect(panel(root).locator(".rv-prov-message")).toHaveText("Soniox has no OpenAI-compatible endpoint");
  await expect(keyBox(root)).toHaveCount(0);

  // A connected provider: a refusal is a red notice (decision 455), the ticks stay.
  await rows(root).filter({ hasText: "OpenAI" }).locator("button").click();
  await models(root).filter({ hasText: "gpt-mini" }).locator("input").check();
  fake.answers.push(envelope(422, "config_write_rejected", "`openai/gpt-mini`: context is required (the cloud model sheet gives none for this model)", "/models/0"));
  const before = fake.stagings().length;
  await panel(root).locator(".rv-prov-add").click();
  await expect(redNotice(root)).toHaveText(["`openai/gpt-mini`: context is required (the cloud model sheet gives none for this model)"]);
  await expect(panel(root).locator(".rv-prov-add")).toHaveText("＋ Add selected (1 of 2)");
  expect(JSON.parse(fake.stagings().at(-1)?.body ?? "null")).toEqual({ models: ["gpt-mini"] });
  expect(fake.stagings().length).toBe(before + 1);

  // Remove beside "✓ Key set" asks first in the panel, then stages.
  await panel(root).locator(".rv-prov-remove").click();
  await expect(panel(root).locator(".rv-prov-question")).toHaveText("Remove OpenAI? Its key and its 1 model are removed when you apply the changes.");
  await panel(root).locator(".rv-prov-confirm .rv-prov-kf-cancel").click();
  await expect(panel(root).locator(".rv-prov-question")).toHaveCount(0);
  expect(fake.stagings().filter((call) => call.method === "DELETE")).toEqual([]);
  await panel(root).locator(".rv-prov-remove").click();
  await panel(root).locator(".rv-prov-confirm-remove").click();
  await expect(panel(root).locator(".rv-prov-question")).toHaveCount(0);
  await expect(root.locator(".rv-cbar-count")).toHaveText("· 1 change");
  const removal = fake.stagings().at(-1);
  expect([removal?.method, removal?.path, removal?.body ?? null]).toEqual(["DELETE", "/admin/endpoints/openai", null]);
  await expect(panel(root).locator(".rv-prov-remove")).toHaveCount(0);

  // Cancel closes the key box and empties it; nothing sent.
  fake.inEffect = [];
  fake.staged = null;
  fake.rows = [];
  await page.clock.runFor(5_000);
  await rows(root).filter({ hasText: "Groq" }).locator("button").click();
  await models(root).nth(0).locator("input").check();
  const sent = fake.stagings().length;
  await panel(root).locator(".rv-prov-add").click();
  await keyInput(root).fill(KEY);
  await keyBox(root).locator(".rv-prov-kf-cancel").click();
  await expect(keyBox(root)).toHaveCount(0);
  await panel(root).locator(".rv-prov-add").click();
  await expect(keyInput(root)).toHaveValue("");
  expect(fake.stagings().length).toBe(sent);
  await keyNowhere(page, opened, fake, logged);
  await expect(root.locator("input[type=password]")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_20_s20_29_s16_27_s16_32_e1_5_connecting_and_adding_models_with_the_key_only_in_the_body_in_a_browser", async ({ page, gateway }) => {
  await connecting(page, browserOpen(page, gateway));
});

test("s20_20_s20_29_s16_27_s16_32_e1_5_connecting_and_adding_models_with_the_key_only_in_the_body_in_workshops_panel", async ({ page, standIn }) => {
  await connecting(page, panelOpen(page, standIn));
});

async function connectingAnthropic(page: Page, open: Open): Promise<void> {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  await page.clock.install();
  const fake = await fakeGateway(page);
  fake.applied = [OPENAI, ANTHROPIC];
  const opened = await open("#/providers");
  const { root } = opened;

  // Anthropic is offered (16.13): no OpenAI-compatible refusal, the key box opens.
  const row = rows(root).filter({ hasText: "Anthropic" });
  await expect(row.locator(".rv-prov-letters")).toHaveText("AN");
  await row.locator("button").click();
  await models(root).filter({ hasText: "claude-b" }).locator("input").check();
  await panel(root).locator(".rv-prov-add").click();
  await expect(panel(root).locator(".rv-prov-message")).toHaveCount(0);
  await expect(keyBox(root).locator(".rv-prov-kf-label")).toHaveText("Anthropic API key");
  await expect(keyInput(root)).toHaveAttribute("type", "text");
  await keyInput(root).fill(KEY);
  await keyBox(root).locator(".rv-prov-connect").click();

  // Staged with the key and the model only: no address, so the Gateway uses its own in Anthropic's format.
  await expect(keyBox(root)).toHaveCount(0);
  await expect(root.locator(".rv-cbar-count")).toHaveText("· 2 changes");
  const connect = fake.stagings().at(-1);
  expect([connect?.method, connect?.path]).toEqual(["POST", "/admin/endpoints/anthropic"]);
  expect(JSON.parse(connect?.body ?? "null")).toEqual({ api_key: KEY, models: ["claude-b"] });

  // After Apply: "✓ Key set" and "✓ Added".
  await root.locator(".rv-cbar-apply").click();
  await expect(redNotice(root)).toHaveCount(0);
  await expect(panel(root).locator(".rv-prov-keyset")).toHaveText("✓ Key set");
  await expect(models(root).filter({ hasText: "claude-b" }).locator(".rv-prov-added")).toHaveText("✓ Added");
  const shown = await opened.frame().evaluate(everyText, true);
  expect(shown.filter((text) => text.includes(KEY)), "never in the page").toEqual([]);
  expect(logged.filter((text) => text.includes(KEY)), "never in the console").toEqual([]);
  expect(fake.calls.filter((call) => `${call.path}${call.search}`.includes(KEY)), "never in an address").toEqual([]);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_19_s20_20_s16_27_s16_25_anthropic_is_offered_and_connected_in_its_own_format_in_a_browser", async ({ page, gateway }) => {
  await connectingAnthropic(page, browserOpen(page, gateway));
});

test("s20_19_s20_20_s16_27_s16_25_anthropic_is_offered_and_connected_in_its_own_format_in_workshops_panel", async ({ page, standIn }) => {
  await connectingAnthropic(page, panelOpen(page, standIn));
});

async function removingOnRemote(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open("#/remote");
  const { root } = opened;
  const details = root.locator(".rv-remote-details");

  await root.locator(".rv-remote-conn").filter({ hasText: "openai" }).locator("button").click();
  await expect(details.locator(".rv-remote-remove")).toHaveText("Remove");
  await details.locator(".rv-remote-remove").click();
  await expect(details.locator(".rv-remote-question")).toHaveText("Remove openai? Its key and its 1 model are removed when you apply the changes.");
  await details.locator(".rv-remote-cancel").click();
  await expect(details.locator(".rv-remote-question")).toHaveCount(0);
  expect(fake.stagings()).toEqual([]);
  await expect(redNotice(root)).toHaveCount(0);

  // A 412, then a refusal: red notices; nothing staged.
  fake.answers.push(envelope(412, "config_revision_stale", "the settings changed"));
  await details.locator(".rv-remote-remove").click();
  await details.locator(".rv-remote-confirm-remove").click();
  await expect(redNotice(root)).toHaveText([STALE]);
  fake.answers.push({ status: 404, body: { error: { message: "no endpoint `openai`", type: "invalid_request_error", code: "endpoint_not_found" } } });
  await details.locator(".rv-remote-remove").click();
  await details.locator(".rv-remote-confirm-remove").click();
  await expect(redNotice(root)).toHaveText([STALE, "no endpoint `openai`"]);
  await expect(root.locator(".rv-cbar")).toBeHidden();

  // Remove, then Remove again: staged with the revision; it waits in the bar,
  // and Remove is no longer offered, so no second removal is sent.
  await details.locator(".rv-remote-remove").click();
  await details.locator(".rv-remote-confirm-remove").click();
  await expect(details.locator(".rv-remote-question")).toHaveCount(0);
  await expect(root.locator(".rv-cbar-count")).toHaveText("· 1 change");
  await expect(details.locator(".rv-remote-remove")).toHaveCount(0);
  await expect(details.locator(".rv-remote-epmodel")).toHaveCount(1);
  const removal = fake.stagings().at(-1);
  expect([removal?.method, removal?.path, removal?.body ?? null]).toEqual(["DELETE", "/admin/endpoints/openai", null]);
  expect(removal?.search).toMatch(/^\?revision=r\d+$/);
  expect(fake.stagings().length).toBe(3);
  await expect(root.locator("input[type=password]")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_26_s20_20_s16_28_remove_on_a_connection_asks_first_then_stages_in_a_browser", async ({ page, gateway }) => {
  await removingOnRemote(page, browserOpen(page, gateway));
});

test("s20_26_s20_20_s16_28_remove_on_a_connection_asks_first_then_stages_in_workshops_panel", async ({ page, standIn }) => {
  await removingOnRemote(page, panelOpen(page, standIn));
});
