// Settings and its Engines section with llama.cpp inside (R-72; decisions
// 280, 281 and 479, the owner's approved sketches sketches/llama-cpp.html and
// sketches/remote-page-v2.html): the rail's Settings item opens the screen
// with only the sections built (System, then Engines at
// `#/settings/engines`, which shows llama.cpp under its heading); the Gateway's
// own install with its release, build, age, update and "What's new" (links
// only to GitHub, everything else as text); the builds with Switch; the
// questions before a large download, cutting off a reply and replacing the
// folder, and the bodies sent after them; the job asked every second with
// its bar and message, then what the page says; and refusals shown as their
// messages (S-20.31, S-20.6, S-20.7). The test answers the llama.cpp routes
// itself, as the Gateway would (directly in a browser, through the stand-in
// Workshop in the panel); nothing reaches GitHub.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One call the page made to a llama.cpp route. */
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

/** The llama.cpp routes, answered by the test. */
interface FakeLlama {
  update: Json;
  backend: Json;
  notes: Json;
  /** The next answers to each POST, in order. */
  readonly posts: Record<string, Reply[]>;
  readonly calls: Call[];
  count(method: string, route: string): number;
  sent(route: string): unknown[];
}

const IDLE = {
  state: "idle",
  operation: null,
  requested_backend: null,
  message: null,
  from_tag: null,
  to_tag: null,
  reload_required: null,
  error: null,
  progress: null,
  phase: null,
  started_at: null,
  finished_at: null,
};

function job(more: Json): Json {
  return { ...IDLE, started_at: "2026-11-22T08:00:00Z", ...more };
}

function update(more: Json = {}): Json {
  return {
    supported: true,
    reason: null,
    source: "own",
    release_repo: "ggml-org/llama.cpp",
    installed_tag: "b12503",
    installed_at: "2026-11-10T08:00:00Z",
    backend: "vulkan",
    latest_tag: "b12620",
    update_available: true,
    stale: true,
    age_days: 12,
    update_size_bytes: 41_000_000,
    error: null,
    job: IDLE,
    ...more,
  };
}

/** The `none` source: no install of the Gateway's own. */
const NONE: Json = {
  supported: false,
  reason: "the Gateway has no llama.cpp install of its own; install one from the Settings page or with runvil-gateway --install-llama-cpp",
  source: "none",
  installed_tag: null,
  installed_at: null,
  backend: null,
  latest_tag: null,
  update_available: false,
  stale: false,
  age_days: null,
  update_size_bytes: null,
};

const option = (backend: string, size: number | null, reason: string | null = null): Json => ({
  backend,
  available: reason === null,
  unavailable_reason: reason,
  release_tag: "b12620",
  asset: reason === null ? `llama-b12620-bin-win-${backend === "cuda" ? "cuda-12.4" : backend}-x64.zip` : null,
  download_size_bytes: size,
});

function backend(more: Json = {}): Json {
  return {
    supported: true,
    reason: null,
    source: "own",
    backend: "vulkan",
    automatic: "vulkan",
    installed_tag: "b12503",
    backend_choice: "auto",
    backend_choice_applied: true,
    options: [
      option("cpu", 38_000_000),
      option("cuda", 1_310_000_000),
      option("rocm", null, "a ROCm build needs an AMD card"),
      option("vulkan", 41_000_000),
      option("metal", null, "<b>Only</b> for Macs"),
    ],
    error: null,
    job: IDLE,
    ...more,
  };
}

const NOTES: Json = {
  matched: true,
  installed_tag: "b12503",
  latest_tag: "b12620",
  changes: [
    {
      summary: "server: <b>fix</b> tool-call parsing <script>window.hacked = 1</script>",
      links: [
        { label: "b12620", url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620" },
        { label: "elsewhere", url: "https://example.com/not-github" },
      ],
    },
    { summary: "vulkan: faster prompt reading", links: [{ label: "b12611", url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12611" }] },
    { summary: "a release page elsewhere", links: [{ label: "b12600", url: "https://example.com/releases/b12600" }] },
  ],
  total_changes: 5,
  truncated: false,
  release_url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620",
  error: null,
};

async function fakeLlama(page: Page): Promise<FakeLlama> {
  const fake: FakeLlama = {
    update: update(),
    backend: backend(),
    notes: NOTES,
    posts: { update: [], install: [], backend: [] },
    calls: [],
    count: (method, route) => fake.calls.filter((call) => call.method === method && call.route === route).length,
    sent: (route) => fake.calls.filter((call) => call.method === "POST" && call.route === route).map((call) => JSON.parse(call.body ?? "null")),
  };
  await page.route(
    (url) => url.pathname.includes("/admin/llama/"),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const name = url.pathname.slice(url.pathname.indexOf("/admin/llama/") + "/admin/llama/".length);
      fake.calls.push({ method: request.method(), route: name, body: request.postData(), origin: url.origin });
      let reply: Reply = { status: 404, body: { error: { message: "not faked", type: "invalid_request_error", code: "not_found" } } };
      if (request.method() === "GET") {
        const body = name === "update" ? fake.update : name === "backend" ? fake.backend : name === "release-notes" ? fake.notes : undefined;
        if (body !== undefined) {
          reply = { status: 200, body };
        }
      } else {
        reply = fake.posts[name]?.shift() ?? reply;
      }
      await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
    },
  );
  return fake;
}

/** The page opened, with the origin its calls go to. */
type Open = () => Promise<{ opened: Opened; callsFrom: string }>;

const directly = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => async () => ({
  opened: await inBrowser(page, gateway),
  callsFrom: gateway.origin,
});

/** Opens Settings from the rail (System first), then its Engines section. */
async function openSettings(root: Root): Promise<void> {
  await root.locator(".rv-rail-item", { hasText: "Settings" }).click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Settings");
  await root.locator(".rv-set-item", { hasText: "Engines" }).click();
  await expect(root.locator(".rv-llama-page-note")).toBeVisible();
}

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

async function settingsShowsLlama(page: Page, open: Open): Promise<void> {
  const fake = await fakeLlama(page);
  const { opened, callsFrom } = await open();
  const { root } = opened;
  await root.locator(".rv-rail-item", { hasText: "Settings" }).click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Settings");
  expect(new URL(opened.frame().url()).hash).toBe("#/settings");
  await expect(root.locator(".rv-rail-item.rv-active .rv-rail-label")).toHaveText("Settings");
  // Only the sections built, in the design's order: System (shown at
  // #/settings), then Engines (decision 479) at its own address, with
  // llama.cpp inside under its own heading; API is its own rail item since
  // 16.48 (decision 533), no longer a section here.
  const sections = root.locator(".rv-set-item");
  await expect(sections).toHaveText(["System", "Gateway", "Engines", "API Keys", "Security"]);
  await expect(sections.first()).toHaveAttribute("aria-current", "page");
  await sections.nth(2).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/settings/engines");
  await expect(sections.nth(2)).toHaveAttribute("aria-current", "page");
  await expect(root.locator(".rv-llama-heading")).toHaveText("llama.cpp");
  await expect(root.locator(".rv-llama-page-note")).toHaveText("The program that runs local models.");

  const installed = root.locator(".rv-llama-installed");
  await expect(installed.locator(".rv-llama-tag")).toHaveText("b12503");
  await expect(installed.locator(".rv-llama-build")).toHaveText("Vulkan (any graphics card)");
  await expect(installed.locator(".rv-llama-age")).toHaveText("installed 12 days ago");
  await expect(installed.locator(".rv-llama-available")).toHaveText("Update available: b12620 (41 MB)");
  await expect(installed.locator(".rv-llama-update")).toHaveText("Update to b12620");

  // What's new, as the sketch: the tag in bold, the summary as text, then
  // "release page", a link only to GitHub.
  expect(fake.count("GET", "release-notes")).toBe(0);
  await installed.locator(".rv-llama-whatsnew").click();
  const changes = installed.locator(".rv-llama-change");
  await expect(changes).toHaveCount(3);
  await expect(changes.locator("b.rv-llama-change-tag")).toHaveText(["b12620", "b12611", "b12600"]);
  await expect(changes.first().locator(".rv-llama-summary")).toHaveText(
    "server: <b>fix</b> tool-call parsing <script>window.hacked = 1</script>",
  );
  await expect(installed.locator(".rv-llama-summary b, .rv-llama-notes script")).toHaveCount(0);
  expect(await opened.frame().evaluate(() => (window as unknown as { hacked?: number }).hacked)).toBeUndefined();
  const links = installed.locator("a.rv-llama-link");
  await expect(links).toHaveText(["release page", "release page"]);
  await expect(changes.nth(2).locator("a")).toHaveCount(0);
  for (const link of await links.evaluateAll((all) => all.map((one) => [one.getAttribute("href"), one.getAttribute("rel")]))) {
    expect(link[0]).toMatch(/^https:\/\/github\.com\//);
    expect(link[1]).toBe("noopener noreferrer");
  }
  await expect(installed.locator(".rv-llama-more")).toHaveText("and 2 more changes, not shown");
  await expect(installed.locator(".rv-llama-whatsnew")).toHaveText("Hide");

  // The builds, one row each, Switch on the ones not installed and available.
  const rows = root.locator(".rv-llama-builds .rv-llama-build-row");
  await expect(rows).toHaveCount(5);
  await expect(root.locator(".rv-llama-automatic")).toHaveText("Vulkan (any graphics card)");
  await expect(root.locator(".rv-llama-newest")).toHaveText("b12620");
  await expect(rows.locator(".rv-llama-size")).toHaveText(["38 MB", "1.31 GB", "a ROCm build needs an AMD card", "41 MB", "<b>Only</b> for Macs"]);
  await expect(rows.locator(".rv-llama-key")).toHaveText(["cpu", "cuda", "rocm", "vulkan", "metal"]);
  await expect(root.locator('.rv-llama-build-row[data-backend="cuda"] .rv-llama-build-label')).toHaveText("NVIDIA (CUDA 12.4)");
  await expect(rows.locator(".rv-llama-switch")).toHaveCount(2);
  await expect(root.locator('.rv-llama-build-row[data-backend="vulkan"] .rv-llama-good')).toHaveText("installed");

  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_31_s20_7_settings_shows_llama_cpp_with_its_release_update_notes_and_builds_in_a_browser", async ({ page, gateway }) => {
  await settingsShowsLlama(page, directly(page, gateway));
});

test("s20_31_s20_7_settings_shows_llama_cpp_with_its_release_update_notes_and_builds_in_workshops_panel", async ({ page, standIn }) => {
  await settingsShowsLlama(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

/** The note below llama.cpp naming the engines planned for later (S-22.25, the owner's decision 623). */
async function enginesNote(page: Page, open: Open): Promise<void> {
  await fakeLlama(page);
  const { opened } = await open();
  const { root } = opened;
  await openSettings(root);
  const later = root.locator(".rv-llama-later");
  await expect(later).toHaveText("More engines are planned: SGLang, vLLM and AMD's NPU engine. They are coming in a later version.");
  // Below llama.cpp: after its builds, the last thing in the section.
  expect(await later.evaluate((own) => own.nextElementSibling === null && own.previousElementSibling !== null)).toBe(true);
  expect(pageErrors(opened)).toEqual([]);
}

test("s22_25_the_engines_note_below_llama_cpp_names_the_engines_coming_later_in_a_browser", async ({ page, gateway }) => {
  await enginesNote(page, directly(page, gateway));
});

test("s22_25_the_engines_note_below_llama_cpp_names_the_engines_coming_later_in_workshops_panel", async ({ page, standIn }) => {
  await enginesNote(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

test("s20_31_s13_10_s13_25_an_update_asks_about_the_large_download_and_the_busy_model_then_shows_its_progress_in_a_browser", async ({
  page,
  gateway,
}) => {
  const fake = await fakeLlama(page);
  fake.update = update({ update_size_bytes: 1_310_000_000 });
  const { opened } = await directly(page, gateway)();
  const { root } = opened;
  await openSettings(root);
  const installed = root.locator(".rv-llama-installed");
  await installed.locator(".rv-llama-update").click();
  const question = installed.locator(".rv-llama-question-text");
  await expect(question).toHaveText("This build is a large download (1.31 GB). Download it?");
  await installed.locator(".rv-llama-no").click();
  await expect(question).toHaveCount(0);
  expect(fake.sent("update")).toEqual([]);

  fake.posts["update"]?.push({
    status: 409,
    body: { error: { message: "1 request(s) are being answered; wait, or update with force (which cuts them off)", type: "invalid_request_error", code: "model_busy" } },
  });
  await installed.locator(".rv-llama-update").click();
  await installed.locator(".rv-llama-yes").click();
  await expect(question).toHaveText("A model is answering now. Updating stops it and cuts off its reply. Update anyway?");
  await expect(installed.locator(".rv-llama-yes")).toHaveText("Update anyway");
  expect(fake.sent("update")).toEqual([{ confirm_large: true }]);
  await expect(root.locator(".rv-notice"), "the refusal became the question").toHaveCount(0);

  const running = job({ state: "running", operation: "update", message: "downloading llama.cpp b12620 (vulkan)", progress: 0.5, phase: "downloading" });
  fake.posts["update"]?.push({ status: 200, body: { started: true, job: running } });
  fake.update = update({ update_size_bytes: 1_310_000_000, job: running });
  await installed.locator(".rv-llama-yes").click();
  const card = root.locator(".rv-llama-job");
  await expect(card.locator(".rv-llama-title")).toHaveText("Updating llama.cpp");
  await expect(card.locator(".rv-llama-message")).toHaveText("downloading llama.cpp b12620 (vulkan)");
  await expect(card.locator(".rv-llama-bar i")).toHaveAttribute("style", /width: 50%/);
  expect(fake.sent("update")).toEqual([{ confirm_large: true }, { confirm_large: true, force: true }]);
  await expect(installed.locator(".rv-llama-update")).toBeDisabled();
  await expect(root.locator(".rv-llama-switch").first()).toBeDisabled();
  // Asked every second while it runs.
  const asked = fake.count("GET", "update");
  await expect.poll(() => fake.count("GET", "update"), { timeout: 4_000 }).toBeGreaterThanOrEqual(asked + 2);

  fake.update = update({
    installed_tag: "b12620",
    latest_tag: "b12620",
    update_available: false,
    update_size_bytes: null,
    age_days: 0,
    job: job({ state: "success", operation: "update", from_tag: "b12503", to_tag: "b12620", reload_required: true, progress: 1, phase: "done", message: "Updated llama.cpp from b12503 to b12620 (vulkan). Reload your model to use it." }),
  });
  await expect(root.locator(".rv-llama-outcome")).toHaveText("llama.cpp b12620 is in place. Load your models again to use it.");
  await expect(card).toHaveCount(0);
  await expect(installed.locator(".rv-llama-current")).toHaveText("Up to date");
  await expect(installed.locator(".rv-llama-age")).toHaveText("installed today");
  // The job asked no more once it ended.
  const done = fake.count("GET", "update");
  await page.waitForTimeout(2_500);
  expect(fake.count("GET", "update")).toBe(done);
  expect(pageErrors(opened)).toEqual([]);
});

test("s20_31_s13_42_installing_with_none_asks_before_replacing_the_folder_and_shows_the_failure_in_a_browser", async ({ page, gateway }) => {
  const fake = await fakeLlama(page);
  fake.update = update({ ...NONE });
  fake.backend = backend({ supported: false, source: "none", backend: null, installed_tag: null });
  const { opened } = await directly(page, gateway)();
  const { root } = opened;
  await openSettings(root);
  const install = root.locator(".rv-llama-install");
  await expect(install.locator(".rv-llama-where")).toHaveText("No llama.cpp was found. Local models cannot load until one is installed.");
  await expect(root.locator(".rv-llama-installed, .rv-llama-builds")).toHaveCount(0);
  const pick = install.locator(".rv-llama-pick option");
  await expect(pick).toHaveText(["Automatic (recommended)", "Processor only", "NVIDIA (CUDA 12.4)", "Vulkan (any graphics card)"]);
  await install.locator(".rv-llama-pick").selectOption("cpu");

  fake.posts["install"]?.push({
    status: 409,
    body: { error: { message: "C:\\x\\llama.cpp holds files that are not the Gateway's own llama.cpp install; install again with replace to replace them", type: "invalid_request_error", code: "llama_folder_not_empty" } },
  });
  await install.locator(".rv-llama-install-button").click();
  await expect(install.locator(".rv-llama-question-text")).toHaveText(
    "The llama.cpp folder already holds other files. Installing replaces what is there now. Go on?",
  );
  await expect(install.locator(".rv-llama-yes")).toHaveText("Replace and install");
  const running = job({ state: "running", operation: "install", message: "downloading llama.cpp b12620 (cpu)", progress: 0.2 });
  fake.posts["install"]?.push({ status: 200, body: { started: true, job: running } });
  fake.update = update({ ...NONE, job: running });
  await install.locator(".rv-llama-yes").click();
  await expect(root.locator(".rv-llama-job .rv-llama-title")).toHaveText("Installing llama.cpp");
  expect(fake.sent("install")).toEqual([{ backend: "cpu" }, { backend: "cpu", replace: true }]);

  fake.update = update({
    ...NONE,
    job: job({ state: "error", operation: "install", message: "The install failed; the llama.cpp folder was left as it was.", error: "the download did not match its <b>checksum</b>", progress: 0.6 }),
  });
  const failed = root.locator(".rv-llama-failed .rv-llama-outcome-line");
  await expect(failed).toHaveText(["The install failed; the llama.cpp folder was left as it was.", "the download did not match its <b>checksum</b>"]);
  await expect(root.locator(".rv-llama-failed b")).toHaveCount(0);
  await expect(install.locator(".rv-llama-install-button")).toBeEnabled();

  // Another refusal is shown as its message.
  fake.posts["install"]?.push({
    status: 409,
    body: { error: { message: "llama.cpp is already being installed or updated", type: "invalid_request_error", code: "llama_update_running" } },
  });
  await install.locator(".rv-llama-install-button").click();
  await expect(root.locator(".rv-notice")).toContainText("llama.cpp is already being installed or updated");
  await expect(install.locator(".rv-llama-question")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("s20_31_s13_41_s13_32_the_automatic_install_shows_as_the_job_and_a_switch_refusal_shows_its_message_in_workshops_panel", async ({
  page,
  standIn,
}) => {
  const fake = await fakeLlama(page);
  const auto = job({ state: "running", operation: "install", message: "unpacking", progress: 0.9, phase: "unpacking" });
  fake.update = update({ ...NONE, job: auto });
  fake.backend = backend({ supported: false, source: "none", backend: null, installed_tag: null, job: auto });
  const opened = await inPanel(page, standIn);
  const { root } = opened;
  await openSettings(root);
  await expect(root.locator(".rv-llama-job .rv-llama-title")).toHaveText("Installing llama.cpp");
  await expect(root.locator(".rv-llama-job .rv-llama-message")).toHaveText("unpacking");
  await expect(root.locator(".rv-llama-install-button")).toBeDisabled();

  fake.backend = backend();
  fake.update = update({
    update_available: false,
    latest_tag: "b12620",
    installed_tag: "b12620",
    age_days: 0,
    update_size_bytes: null,
    job: job({ state: "success", operation: "install", to_tag: "b12620", reload_required: false, progress: 1, message: "Installed llama.cpp b12620 (vulkan)." }),
  });
  await expect(root.locator(".rv-llama-outcome")).toHaveText("llama.cpp b12620 is installed.");
  await expect(root.locator(".rv-llama-installed .rv-llama-tag")).toHaveText("b12620");

  const refusal = "No cpu llama.cpp build is available for this <b>machine</b>.";
  fake.posts["backend"]?.push({ status: 200, body: { started: false, reason: "llama_backend_unavailable", message: refusal, job: IDLE } });
  await root.locator('.rv-llama-build-row[data-backend="cpu"] .rv-llama-switch').click();
  await expect(root.locator(".rv-notice.rv-error")).toContainText(refusal);
  await expect(root.locator(".rv-notice b")).toHaveCount(0);

  // A build already set is said plainly, in green (S-13.32's `llama_backend_selected`).
  const selected = "llama.cpp is already set to cpu.";
  fake.posts["backend"]?.push({ status: 200, body: { started: false, reason: "llama_backend_selected", message: selected, job: IDLE } });
  await root.locator('.rv-llama-build-row[data-backend="cpu"] .rv-llama-switch').click();
  await expect(root.locator(".rv-notice.rv-success")).toContainText(selected);
  await expect(root.locator(".rv-notice.rv-error")).toHaveCount(1);
  expect(fake.sent("backend")).toEqual([{ backend: "cpu" }, { backend: "cpu" }]);
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(standIn.origin);
  }
  expect(pageErrors(opened)).toEqual([]);
});
