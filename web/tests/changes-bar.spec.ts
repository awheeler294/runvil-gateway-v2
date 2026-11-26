// The "changes not applied" bar, in both modes (R-72; S-20.21, S-20.6,
// S-20.4, C-8.2, E-1.2, E-1.3; the owner's approved sketch
// sketches/changes-not-applied-bar.html): on every screen while something
// is staged, with its count; Review's rows (now, after, when; a key only in
// words) and the restart line; Apply with "Applying…" and "Settings
// applied"; every refusal shown in the review; a 412 on Apply showing the
// new review; Revert asking first in the page's own panel and "Changes
// reverted."; the restart notice until the page is reopened; `apply` and
// `revert` told to Workshop. The test answers the changes routes itself
// (directly in a browser, through the stand-in Workshop in the panel),
// except in the last tests, where a program stages a change on the real
// Gateway.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";
import type { TestGateway } from "./harness/gateway.ts";
import type { StandIn } from "./harness/standin.ts";

type Json = Record<string, unknown>;

/** An answer the fake gives. */
interface Reply {
  readonly status: number;
  readonly body: unknown;
  /** Done as the answer is given, such as another staging meanwhile. */
  readonly then?: () => void;
}

/** One call the page made to a changes route. */
interface Call {
  readonly method: string;
  readonly route: string;
  readonly search: string;
  readonly origin: string;
}

/** The changes routes (S-2.8 to S-2.10), answered by the test. */
interface FakeChanges {
  dirty: boolean;
  revision: string;
  pending: Json;
  /** The next answers to Apply and Revert, in order; a 200 leaves nothing staged. */
  readonly replies: { apply: Reply[]; revert: Reply[] };
  /** While true, Apply waits until `release`. */
  hold: boolean;
  release(): Promise<void>;
  readonly calls: Call[];
  count(route: string): number;
}

const NEVER_SHOWN = "sk-should-never-show";

/** The sketch's kinds of change, a key among them. */
const ROWS = [
  { path: "endpoint.groq", running: null, pending: { base_url: "https://api.groq.com/openai/v1" }, applies: "apply" },
  { path: "endpoint.groq.api_key", running: null, pending: "***", applies: "apply", secret: true },
  { path: "local.max_loaded_models", running: 2, pending: 3, applies: "next_load" },
  { path: "hf.token", running: `${NEVER_SHOWN}-1`, pending: `${NEVER_SHOWN}-2`, applies: "next_download", secret: true },
  { path: "stt.model", running: "a", pending: "<b>b</b>", applies: "next_start" },
];

function pending(rows: readonly Json[], more: Json = {}): Json {
  return {
    pending: true,
    config: {},
    changes: rows,
    restart_required: rows.some((row) => row["applies"] === "next_start"),
    profile: { active_profile: null },
    file_changed_since_staged: false,
    ...more,
  };
}

function refusal(status: number, code: string, message: string): Reply {
  return { status, body: { error: { message, type: status >= 500 ? "server_error" : "invalid_request_error", code } } };
}

async function fakeChanges(page: Page): Promise<FakeChanges> {
  let made = 1;
  const held: Route[] = [];
  const answer = async (route: Route, name: string): Promise<void> => {
    const queue = name === "apply" ? fake.replies.apply : fake.replies.revert;
    const reply = queue.shift() ?? refusal(404, "not_found", "not faked");
    reply.then?.();
    let body = reply.body;
    if (reply.status === 200) {
      fake.dirty = false;
      made += 1;
      fake.revision = `r${made}`;
      body = { ...(reply.body as Json), revision: fake.revision };
    }
    await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(body) });
  };
  const fake: FakeChanges = {
    dirty: true,
    revision: "r1",
    pending: pending(ROWS),
    replies: { apply: [], revert: [] },
    hold: false,
    async release() {
      fake.hold = false;
      for (const route of held.splice(0)) {
        await answer(route, "apply");
      }
    },
    calls: [],
    count: (route) => fake.calls.filter((call) => call.route === route).length,
  };
  await page.route(
    (url) => /\/admin\/config-(dirty|pending|apply|revert)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const name = url.pathname.slice(url.pathname.lastIndexOf("config-") + "config-".length);
      fake.calls.push({ method: request.method(), route: name, search: url.search, origin: url.origin });
      if (name === "dirty") {
        const body = { dirty: fake.dirty, files: fake.dirty ? ["gateway.toml"] : [], sections: [], revision: fake.revision };
        await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
      } else if (name === "pending") {
        await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ ...fake.pending, revision: fake.revision }) });
      } else if (name === "apply" && fake.hold) {
        held.push(route);
      } else {
        await answer(route, name);
      }
    },
  );
  return fake;
}

/** The page opened, with the origin its calls go to and, in the panel, what it told Workshop. */
type Open = () => Promise<{ opened: Opened; callsFrom: string; actions: () => Promise<string[] | null> }>;

function tab(page: Page, gateway: TestGateway): Open {
  return async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin, actions: () => Promise.resolve(null) });
}

function workshop(page: Page, standIn: StandIn): Open {
  return async () => ({
    opened: await inPanel(page, standIn),
    callsFrom: standIn.origin,
    actions: () => page.evaluate(() => Reflect.get(window, "rvStandInActions") as string[]),
  });
}

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

const bar = (root: Root) => root.locator(".rv-cbar");
const review = (root: Root) => root.locator(".rv-review");
const problem = (root: Root) => root.locator(".rv-review-problem-text");

/**
 * Every place in the page a key could show: the text, every element's
 * attributes (title, value, data-*, aria-* and the rest) and form values.
 */
function everyText(): string[] {
  const found = [document.body.innerText];
  for (const element of Array.from(document.querySelectorAll("*"))) {
    for (const attribute of Array.from(element.attributes)) {
      found.push(attribute.value);
    }
    if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) {
      found.push(element.value);
    }
  }
  return found;
}

async function reviewShown(page: Page, open: Open): Promise<void> {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const fake = await fakeChanges(page);
  const { opened, callsFrom } = await open();
  const { root } = opened;
  await expect(bar(root).locator(".rv-cbar-title")).toHaveText("Changes not applied yet");
  await expect(bar(root).locator(".rv-cbar-count")).toHaveText("· 5 changes");
  await expect(bar(root).locator("button")).toHaveText(["Review", "Apply", "Revert"]);

  // On every screen.
  await root.locator(".rv-rail-item", { hasText: "Settings" }).click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Settings");
  await expect(bar(root).locator(".rv-cbar-count")).toHaveText("· 5 changes");

  await bar(root).locator(".rv-cbar-review").click();
  await expect(bar(root).locator(".rv-cbar-review")).toHaveText("Hide review");
  const rows = review(root).locator(".rv-review-row");
  await expect(review(root).locator(".rv-review-head span")).toHaveText(["Setting", "Now", "After", "Takes effect"]);
  await expect(rows.locator(".rv-review-path")).toHaveText(ROWS.map((row) => row.path));
  await expect(rows.locator(".rv-review-now")).toHaveText(["—", "—", "2", "(unchanged)", "a"]);
  await expect(rows.locator(".rv-review-after")).toHaveText([
    '{"base_url":"https://api.groq.com/openai/v1"}',
    "(new key)",
    "3",
    "(new key)",
    "<b>b</b>",
  ]);
  await expect(rows.locator(".rv-review-when")).toHaveText(["at once", "at once", "next load", "next download", "next start"]);
  await expect(rows.locator(".rv-review-restart")).toHaveText(["next start"]);
  await expect(review(root).locator(".rv-review-foot")).toHaveText("Some of these take effect when the Gateway restarts.");
  await expect(review(root).locator("b")).toHaveCount(0);
  await expect(problem(root)).toHaveCount(0);
  // A key is never shown, nor kept anywhere in the browser.
  const shown = await opened.frame().evaluate(everyText);
  expect(shown.filter((text) => text.includes(NEVER_SHOWN))).toEqual([]);
  expect(logged.filter((text) => text.includes(NEVER_SHOWN)), "nor in the console").toEqual([]);
  expect(fake.calls.filter((call) => call.search.includes(NEVER_SHOWN)), "nor in an address").toEqual([]);
  expect(await opened.frame().evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);

  // gateway.toml changed by hand since: the review says so before Apply (E-1.3).
  fake.pending = pending(ROWS.slice(0, 1), { file_changed_since_staged: true });
  fake.revision = "r1b";
  await expect(problem(root)).toHaveText(
    "gateway.toml was changed by hand after these changes were staged: stage them again or revert them.",
    { timeout: 15_000 },
  );
  await expect(bar(root).locator(".rv-cbar-count")).toHaveText("· 1 change");
  await bar(root).locator(".rv-cbar-review").click();
  await expect(review(root)).toHaveCount(0);
  expect(fake.count("apply") + fake.count("revert")).toBe(0);
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_21_s2_8_the_bar_and_its_review_show_on_every_screen_keys_only_in_words_in_a_browser", async ({ page, gateway }) => {
  await reviewShown(page, tab(page, gateway));
});

test("s20_21_s2_8_the_bar_and_its_review_show_on_every_screen_keys_only_in_words_in_workshops_panel", async ({ page, standIn }) => {
  await reviewShown(page, workshop(page, standIn));
});

async function applyAndRefusals(page: Page, open: Open): Promise<void> {
  const fake = await fakeChanges(page);
  const { opened, callsFrom, actions } = await open();
  const { root } = opened;
  const apply = bar(root).locator(".rv-cbar-apply");
  await expect(bar(root).locator(".rv-cbar-count")).toHaveText("· 5 changes");

  // "Applying…" until the answer; the buttons wait.
  fake.hold = true;
  fake.replies.apply.push(refusal(409, "config_file_changed", "gateway.toml was changed by hand after these changes were staged: stage them again or revert them."));
  await apply.click();
  await expect(bar(root).locator(".rv-cbar-applying")).toHaveText("Applying…");
  await expect(bar(root).locator("button:disabled")).toHaveCount(3);
  await fake.release();
  await expect(bar(root).locator(".rv-cbar-applying")).toHaveCount(0);
  await expect(problem(root)).toHaveText("gateway.toml was changed by hand after these changes were staged: stage them again or revert them.");
  await expect(review(root).locator(".rv-review-row")).toHaveCount(5);

  // Every other refusal is shown there too; the edit stays staged.
  for (const reply of [
    refusal(422, "config_write_rejected", "in config: 2 problem(s): timeouts.load_stall_seconds must be at least 1; model name \"<b>a</b>\" is used more than once"),
    refusal(500, "apply_reload_failed", "the home-network address could not be opened"),
    refusal(500, "config_write_error", "gateway.toml could not be written"),
    refusal(503, "apply_cancelled", "the apply was cancelled"),
  ]) {
    fake.replies.apply.push(reply);
    await apply.click();
    await expect(problem(root)).toHaveText(((reply.body as Json)["error"] as Json)["message"] as string);
    await expect(bar(root)).toBeVisible();
  }
  await expect(review(root).locator("b")).toHaveCount(0);
  await expect(root.locator(".rv-notice.rv-error")).toHaveCount(0);

  // A 412: the new review is shown instead, and the next Apply carries its revision.
  fake.replies.apply.push({
    ...refusal(412, "config_revision_stale", "The settings changed since you read them (now at revision r7)"),
    then() {
      fake.pending = pending(ROWS.slice(2, 4));
      fake.revision = "r7";
    },
  });
  await apply.click();
  await expect(review(root).locator(".rv-review-path")).toHaveText(["local.max_loaded_models", "hf.token"]);
  await expect(bar(root).locator(".rv-cbar-count")).toHaveText("· 2 changes");
  await expect(problem(root)).toHaveCount(0);
  await expect(review(root).locator(".rv-review-foot")).toHaveCount(0);

  // Applied, needing a restart: the notices, the bar goes, Workshop is told.
  fake.replies.apply.push({ status: 200, body: { applied: true, reloaded: true, restart_required: true } });
  await apply.click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  const restart = root.locator(".rv-notice.rv-restart");
  await expect(restart).toHaveText("Restart the Gateway for these changes: Quit it from the tray and start it again.");
  await expect(restart.locator("button")).toHaveCount(0);
  await expect(bar(root)).toHaveCount(0);
  const applies = fake.calls.filter((call) => call.route === "apply").map((call) => call.search);
  expect(applies).toEqual([...Array<string>(6).fill("?revision=r1"), "?revision=r7"]);
  if ((await actions()) !== null) {
    await expect.poll(actions).toEqual(["apply"]);
  }

  // The restart notice stays on every screen until the page is reopened.
  await root.locator(".rv-rail-item", { hasText: "Settings" }).click();
  await expect(restart).toBeVisible();
  await page.reload();
  await expect(root.locator("html")).toHaveAttribute("data-ready", "true");
  await expect(root.locator(".rv-rail-item").first()).toBeVisible();
  await expect(restart).toHaveCount(0);
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_21_e1_3_apply_shows_applying_every_refusal_in_the_review_a_412_and_the_restart_notice_in_a_browser", async ({ page, gateway }) => {
  await applyAndRefusals(page, tab(page, gateway));
});

test("s20_21_e1_3_apply_shows_applying_every_refusal_in_the_review_a_412_and_the_restart_notice_in_workshops_panel", async ({ page, standIn }) => {
  await applyAndRefusals(page, workshop(page, standIn));
});

async function revertAsksFirst(page: Page, open: Open): Promise<void> {
  const fake = await fakeChanges(page);
  const { opened, actions } = await open();
  const { root } = opened;
  const question = root.locator(".rv-cbar-confirm");
  await bar(root).locator(".rv-cbar-revert").click();
  await expect(question.locator(".rv-cbar-question")).toHaveText(
    "Revert all 5 changes? They are thrown away, and the settings in use stay as they are.",
  );
  await question.locator(".rv-cbar-no").click();
  await expect(question).toHaveCount(0);
  expect(fake.count("revert")).toBe(0);

  fake.replies.revert.push(refusal(500, "config_write_error", "gateway.toml.next could not be deleted"));
  await bar(root).locator(".rv-cbar-revert").click();
  await question.locator(".rv-cbar-yes").click();
  await expect(problem(root)).toHaveText("gateway.toml.next could not be deleted");

  fake.replies.revert.push({
    ...refusal(412, "config_revision_stale", "The settings changed since you read them (now at revision r5)"),
    then() {
      fake.revision = "r5";
    },
  });
  await review(root).locator(".rv-review-revert").click();
  await question.locator(".rv-cbar-yes").click();
  // Decision 477's words for a 412 on Revert.
  await expect(problem(root)).toHaveText("The settings changed since you opened this. Look over the changes and choose Revert again.");

  fake.replies.revert.push({ status: 200, body: { reverted: ["gateway.toml.next"] } });
  await bar(root).locator(".rv-cbar-revert").click();
  await question.locator(".rv-cbar-yes").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Changes reverted.");
  await expect(bar(root)).toHaveCount(0);
  expect(fake.calls.filter((call) => call.route === "revert").map((call) => call.search)).toEqual([
    "?revision=r1",
    "?revision=r1",
    "?revision=r5",
  ]);
  if ((await actions()) !== null) {
    await expect.poll(actions).toEqual(["revert"]);
  }
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_21_s20_6_revert_asks_first_in_the_pages_own_panel_in_a_browser", async ({ page, gateway }) => {
  await revertAsksFirst(page, tab(page, gateway));
});

test("s20_21_s20_6_revert_asks_first_in_the_pages_own_panel_in_workshops_panel", async ({ page, standIn }) => {
  await revertAsksFirst(page, workshop(page, standIn));
});

/** The Gateway's answer to `method path` with the key, as a program calls it. */
async function program(gateway: TestGateway, method: string, path: string, body?: unknown): Promise<Json> {
  const init: RequestInit = { method, headers: { authorization: `Bearer ${gateway.apiKey}`, "content-type": "application/json" } };
  if (body !== undefined) {
    init.body = JSON.stringify(body);
  }
  const answer = await fetch(`${gateway.origin}${path}`, init);
  const read = (await answer.json()) as Json;
  expect(answer.status, JSON.stringify(read)).toBe(200);
  return read;
}

/** Stages a new `local.max_loaded_models` on the real Gateway, as a program would; gives it. */
async function stageByProgram(gateway: TestGateway): Promise<number> {
  const read = await program(gateway, "GET", "/admin/config");
  const settings = read["settings"] as Record<string, Json>;
  const now = Number(settings["local.max_loaded_models"]?.["value"] ?? 1);
  const config = read["config"] as Json;
  const local = (config["local"] ?? {}) as Json;
  await program(gateway, "PUT", `/admin/config?revision=${encodeURIComponent(String(read["revision"]))}`, {
    config: { ...config, local: { ...local, max_loaded_models: now + 1 } },
  });
  return now + 1;
}

async function stagedByAProgram(gateway: TestGateway, open: Open): Promise<void> {
  const { opened, actions } = await open();
  const { root } = opened;
  await expect(root.locator(".rv-screen-name")).toHaveText("Local");
  await expect(bar(root)).toHaveCount(0);

  // Staged by a program holding the key: the bar shows at the next ask.
  const after = await stageByProgram(gateway);
  await expect(bar(root).locator(".rv-cbar-count")).toHaveText("· 1 change", { timeout: 15_000 });
  await bar(root).locator(".rv-cbar-review").click();
  const row = review(root).locator(".rv-review-row");
  await expect(row.locator(".rv-review-path")).toHaveText("local.max_loaded_models");
  await expect(row.locator(".rv-review-after")).toHaveText(String(after));
  await expect(row.locator(".rv-review-when")).toHaveText("next load");

  await bar(root).locator(".rv-cbar-apply").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  await expect(bar(root)).toHaveCount(0);
  await expect(root.locator(".rv-notice.rv-restart")).toHaveCount(0);
  expect((await program(gateway, "GET", "/admin/config-dirty"))["dirty"]).toBe(false);

  await stageByProgram(gateway);
  await expect(bar(root)).toBeVisible({ timeout: 15_000 });
  await bar(root).locator(".rv-cbar-revert").click();
  await root.locator(".rv-cbar-confirm .rv-cbar-yes").click();
  await expect(root.locator(".rv-notice.rv-success", { hasText: "Changes reverted." })).toBeVisible();
  await expect(bar(root)).toHaveCount(0);
  expect((await program(gateway, "GET", "/admin/config-dirty"))["dirty"]).toBe(false);
  if ((await actions()) !== null) {
    await expect.poll(actions).toEqual(["apply", "revert"]);
  }
  await expect(root.locator(".rv-notice.rv-error")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_21_c8_2_a_change_staged_by_a_program_shows_and_is_applied_and_reverted_on_the_real_gateway_in_a_browser", async ({ page, gateway }) => {
  await stagedByAProgram(gateway, tab(page, gateway));
});

test("s20_21_c8_2_a_change_staged_by_a_program_shows_and_is_applied_and_reverted_on_the_real_gateway_in_workshops_panel", async ({
  page,
  gateway,
  standIn,
}) => {
  await stagedByAProgram(gateway, workshop(page, standIn));
});
