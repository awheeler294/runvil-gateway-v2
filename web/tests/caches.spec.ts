// Settings, System and its Caches card, in both modes (R-72; decisions 280
// and 281, the owner's approved sketch sketches/models-on-computer.html):
// System comes first and `#/settings` opens it; the caches with their size,
// folders, entry count and reason, the Gateway's own first, the total and
// the free space; Refresh with `refresh=1`; a Hugging Face row's contents;
// tick boxes only where the Gateway can clear, the models folder never
// ticked for you; Clear asking first and listing what goes, then sending the
// ticked keys and showing what was freed and any errors; a refusal shown as
// its message; everything from the Gateway as text (S-20.33, S-20.6,
// S-20.7). The test answers the cache routes itself, as the Gateway would
// (directly in a browser, through the stand-in Workshop in the panel).

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One call the page made to a cache route: `""`, `/hf_hub` or `/clear`. */
interface Call {
  readonly method: string;
  readonly route: string;
  readonly search: string;
  readonly body: string | null;
  readonly origin: string;
}

/** An answer the fake gives: a status and a JSON body. */
interface Reply {
  readonly status: number;
  readonly body: unknown;
}

/** The cache routes, answered by the test. */
interface FakeCaches {
  list: Json;
  entries: Json;
  /** The next answers to `POST /admin/caches/clear`, in order. */
  readonly clears: Reply[];
  readonly calls: Call[];
  count(method: string, route: string): number;
}

const OTHER = "This cache belongs to another program; the Gateway only clears its own.";
const HF = "The Gateway never deletes from the Hugging Face cache.";
const LLAMA = "The Gateway never clears its llama.cpp install.";
const LINK = "Cache root is a symlink: C:\\Users\\me\\<b>cuda</b>";
const WARNING = "Never ticked for you. Clearing it deletes every model in it, files you put there by hand included.";

function row(key: string, group: string, path: string, more: Json = {}): Json {
  return {
    key,
    group,
    opt_in: false,
    paths: [path],
    measured_paths: [path],
    size_bytes: 0,
    entry_count: 0,
    system_disk_bytes: null,
    present: true,
    clearable: false,
    clear_size_bytes: 0,
    clear_entry_count: 0,
    blocked_reason: null,
    ...more,
  };
}

function runtime(more: Json = {}): Json {
  return row("gateway_runtime", "gateway", "C:\\Users\\me\\.runvil\\runtime", {
    clearable: true,
    size_bytes: 612_000_000,
    clear_size_bytes: 600_000_000,
    entry_count: 2,
    ...more,
  });
}

/** In the Gateway's order: other programs, Hugging Face, then its own. */
function list(more: Json = {}, own: Json = runtime()): Json {
  return {
    caches: [
      row("uv", "packages", "C:\\Users\\me\\AppData\\Local\\uv\\Cache", { size_bytes: 1_300_000_000, entry_count: 6, blocked_reason: OTHER }),
      row("cuda", "compile", "C:\\Users\\me\\<b>cuda</b>", { blocked_reason: LINK }),
      row("vllm", "compile", "", { present: false, paths: [], measured_paths: [], blocked_reason: OTHER }),
      row("hf_hub", "models", "C:\\Users\\me\\.cache\\huggingface\\hub", { opt_in: true, size_bytes: 61_400_000_000, entry_count: 3, system_disk_bytes: 61_400_000_000, blocked_reason: HF }),
      row("gateway_models", "gateway", "C:\\Users\\me\\.runvil\\models", { opt_in: true, clearable: true, size_bytes: 38_200_000_000, clear_size_bytes: 38_000_000_000, entry_count: 4 }),
      own,
      row("gateway_llama_cpp", "gateway", "C:\\Users\\me\\.runvil\\cache\\llama.cpp", { opt_in: true, size_bytes: 188_000_000, entry_count: 1, blocked_reason: LLAMA }),
    ],
    total_bytes: 101_700_000_000,
    clearable_bytes: 600_000_000,
    free_bytes: 112_000_000_000,
    total_disk_bytes: 511_000_000_000,
    refreshing: false,
    ...more,
  };
}

const ENTRIES: Json = {
  entries: [
    { name: "models--Qwen--Qwen3-8B-GGUF", path: "C:\\Users\\me\\.cache\\huggingface\\hub\\models--Qwen--Qwen3-8B-GGUF", size_bytes: 5_027_782_656 },
    { name: "models--<b>odd</b>", path: "C:\\Users\\me\\.cache\\huggingface\\hub\\models--<b>odd</b>", size_bytes: 806_058_240 },
    { name: "version.txt", path: "C:\\Users\\me\\.cache\\huggingface\\hub\\version.txt", size_bytes: 1 },
  ],
  truncated: true,
};

async function fakeCaches(page: Page): Promise<FakeCaches> {
  const fake: FakeCaches = {
    list: list(),
    entries: ENTRIES,
    clears: [],
    calls: [],
    count: (method, route) => fake.calls.filter((call) => call.method === method && call.route === route).length,
  };
  await page.route(
    (url) => url.pathname.includes("/admin/caches"),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const name = url.pathname.slice(url.pathname.indexOf("/admin/caches") + "/admin/caches".length);
      fake.calls.push({ method: request.method(), route: name, search: url.search, body: request.postData(), origin: url.origin });
      let reply: Reply = { status: 404, body: { error: { message: "not faked", type: "invalid_request_error", code: "not_found" } } };
      if (request.method() === "GET") {
        reply = { status: 200, body: name === "" ? fake.list : fake.entries };
      } else if (name === "/clear") {
        reply = fake.clears.shift() ?? reply;
      }
      await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
    },
  );
  return fake;
}

/** The page opened, with the origin its calls go to. */
type Open = () => Promise<{ opened: Opened; callsFrom: string }>;

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

/** Opens Settings from the rail: System is first and shown. */
async function openSystem(opened: Opened): Promise<void> {
  const { root } = opened;
  await root.locator(".rv-rail-item", { hasText: "Settings" }).click();
  await expect(root.locator(".rv-screen-name")).toHaveText("Settings");
  expect(new URL(opened.frame().url()).hash).toBe("#/settings");
  const sections = root.locator(".rv-set-item");
  // API is its own rail item since 16.48 (decision 533); API Keys (Secrets until decision 624) since 18.9, Security since 18.10.
  await expect(sections).toHaveText(["System", "Gateway", "Engines", "API Keys", "Security"]);
  await expect(sections.first()).toHaveAttribute("aria-current", "page");
  await expect(root.locator(".rv-caches-card")).toBeVisible();
}

const cacheRow = (root: Root, key: string) => root.locator(`.rv-cache-row[data-key="${key}"]`);

async function cachesShown(page: Page, open: Open): Promise<void> {
  const fake = await fakeCaches(page);
  const { opened, callsFrom } = await open();
  const { root } = opened;
  await openSystem(opened);
  const card = root.locator(".rv-caches-card");
  await expect(card.locator(".rv-caches-heading")).toHaveText("Caches");
  await expect(card.locator(".rv-caches-free")).toHaveText("Free space: 112.0 GB");
  expect(fake.calls.map((call) => [call.method, call.route, call.search])).toEqual([["GET", "", ""]]);

  // The Gateway's own rows first, then Hugging Face, then the rest; a cache
  // with no folder is left out.
  const rows = card.locator(".rv-cache-row");
  await expect(rows.locator(".rv-cache-label")).toHaveText([
    "Models folder (Gateway downloads)",
    "Runtime files (Gateway)",
    "llama.cpp install (Gateway)",
    "Hugging Face cache",
    "uv (Python packages)",
    "CUDA compute cache",
  ]);
  await expect(rows.locator(".rv-cache-size")).toHaveText(["38.2 GB", "612 MB", "188 MB", "61.4 GB", "1.3 GB", "0 KB"]);
  await expect(rows.locator(".rv-cache-count")).toHaveText(["4 entries", "2 entries", "1 entry", "3 entries", "6 entries", "0 entries"]);
  await expect(cacheRow(root, "gateway_runtime").locator(".rv-cache-path")).toHaveText("C:\\Users\\me\\.runvil\\runtime");
  await expect(card.locator(".rv-caches-total")).toHaveText("101.7 GB");

  // Tick boxes only where the Gateway can clear; none ticked for you; the
  // models folder says what clearing it does; every other row its reason.
  await expect(rows.locator(".rv-cache-box")).toHaveCount(2);
  await expect(cacheRow(root, "gateway_models").locator(".rv-cache-box")).not.toBeChecked();
  await expect(cacheRow(root, "gateway_runtime").locator(".rv-cache-box")).not.toBeChecked();
  await expect(cacheRow(root, "gateway_models").locator(".rv-cache-warning")).toHaveText(WARNING);
  await expect(rows.locator(".rv-cache-reason")).toHaveText([LLAMA, HF, OTHER, LINK]);
  await expect(cacheRow(root, "cuda").locator(".rv-cache-path")).toHaveText("C:\\Users\\me\\<b>cuda</b>");
  await expect(card.locator("b:not(.rv-caches-total)")).toHaveText(["Total"]);
  await expect(card.locator(".rv-caches-clear")).toBeDisabled();

  // A Hugging Face row's contents, asked once; cut short is said.
  await expect(card.locator(".rv-cache-contents")).toHaveCount(1);
  const contents = cacheRow(root, "hf_hub").locator(".rv-cache-contents");
  await contents.click();
  // Drawn afresh, the same control keeps the keyboard's focus.
  await expect(contents).toHaveText("Hide");
  await expect(contents).toBeFocused();
  const entries = card.locator('.rv-cache-contents-row[data-key="hf_hub"]');
  await expect(entries.locator(".rv-cache-entry-name")).toHaveText(["models--Qwen--Qwen3-8B-GGUF", "models--<b>odd</b>", "version.txt"]);
  await expect(entries.locator(".rv-cache-entry-size")).toHaveText(["5.0 GB", "806 MB", "0 KB"]);
  await expect(entries.locator(".rv-cache-entries-note")).toHaveText("Measuring ran out of time, so this list or some sizes are short.");
  await expect(contents).toHaveText("Hide");
  await contents.click();
  await expect(entries).toHaveCount(0);
  await contents.click();
  await expect(entries.locator(".rv-cache-entry")).toHaveCount(3);
  expect(fake.count("GET", "/hf_hub")).toBe(1);

  // Refresh measures again, with refresh=1; a row still measured is said,
  // and nothing can be ticked until every size is known.
  fake.list = list({ refreshing: true, free_bytes: 90_000_000_000 }, runtime({ size_bytes: 5_000_000 }));
  const refresh = card.locator(".rv-caches-refresh");
  await refresh.click();
  await expect(cacheRow(root, "gateway_runtime").locator(".rv-cache-size")).toHaveText("5 MB");
  await expect(card.locator(".rv-caches-free")).toHaveText("Free space: 90.0 GB");
  await expect(card.locator(".rv-caches-status")).toHaveText("Some caches are still being measured; Refresh shows their newest sizes.");
  await expect(refresh).toBeFocused();
  await expect(rows.locator(".rv-cache-box:disabled")).toHaveCount(2);
  await expect(cacheRow(root, "gateway_runtime").locator(".rv-cache-box")).toHaveAttribute(
    "title",
    "Some caches are still being measured; Refresh shows their newest sizes.",
  );
  await expect(card.locator(".rv-caches-clear")).toBeDisabled();
  expect(fake.calls.filter((call) => call.route === "").map((call) => call.search)).toEqual(["", "?refresh=1"]);

  // The section's own address shows it.
  await root.locator(".rv-set-item", { hasText: "System" }).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/settings/system");
  await expect(root.locator(".rv-caches-card .rv-caches-heading")).toHaveText("Caches");
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_33_s20_7_settings_system_shows_the_caches_sizes_free_space_refresh_and_contents_in_a_browser", async ({ page, gateway }) => {
  await cachesShown(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_33_s20_7_settings_system_shows_the_caches_sizes_free_space_refresh_and_contents_in_workshops_panel", async ({ page, standIn }) => {
  await cachesShown(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});

async function clearAsksFirst(page: Page, open: Open): Promise<void> {
  const fake = await fakeCaches(page);
  const { opened, callsFrom } = await open();
  const { root } = opened;
  await openSystem(opened);
  const card = root.locator(".rv-caches-card");
  const clear = card.locator(".rv-caches-clear");
  const question = card.locator(".rv-caches-question");

  // It asks first, listing what goes; Cancel sends nothing.
  await cacheRow(root, "gateway_runtime").locator(".rv-cache-box").click();
  await expect(clear).toBeEnabled();
  await expect(cacheRow(root, "gateway_runtime").locator(".rv-cache-box")).toBeFocused();
  await clear.click();
  await expect(question.locator(".rv-caches-question-text")).toContainText("Delete these? This cannot be undone.");
  await expect(question.locator(".rv-caches-question-item")).toHaveText(["Runtime files (Gateway) (600 MB)"]);
  await expect(question.locator(".rv-caches-question-note")).toHaveCount(0);
  await question.locator(".rv-caches-no").click();
  await expect(question).toHaveCount(0);
  expect(fake.count("POST", "/clear")).toBe(0);

  // With the models folder ticked by hand, the sketch's note.
  await cacheRow(root, "gateway_models").locator(".rv-cache-box").click();
  await clear.click();
  await expect(question.locator(".rv-caches-question-item")).toHaveText([
    "Models folder (Gateway downloads) (38.0 GB), files you put there by hand included",
    "Runtime files (Gateway) (600 MB)",
  ]);
  await expect(question.locator(".rv-caches-question-note")).toHaveText("Models named by their own path in the settings are kept.");

  fake.clears.push({
    status: 200,
    body: {
      results: [
        { key: "gateway_models", freed_bytes: 200_000_000, removed_entries: 1, errors: ["could not delete C:\\Users\\me\\.runvil\\models\\<b>x</b>.gguf: Access is denied. (os error 5)"] },
        { key: "gateway_runtime", freed_bytes: 600_000_000, removed_entries: 1, errors: ["C:\\Users\\me\\.runvil\\runtime\\llama-cpu-0123456789abcdef is in use"] },
      ],
      freed_bytes: 800_000_000,
      sizes: list({}, runtime({ size_bytes: 12_000_000, clear_size_bytes: 0 })),
    },
  });
  await question.locator(".rv-caches-yes").click();
  const outcome = card.locator(".rv-caches-outcome.rv-caches-warn .rv-caches-outcome-line");
  await expect(outcome).toHaveText([
    "Freed 800 MB from 2 caches.",
    "Models folder (Gateway downloads): could not delete C:\\Users\\me\\.runvil\\models\\<b>x</b>.gguf: Access is denied. (os error 5)",
    "Runtime files (Gateway): C:\\Users\\me\\.runvil\\runtime\\llama-cpu-0123456789abcdef is in use",
  ]);
  await expect(card.locator(".rv-caches-outcome b")).toHaveCount(0);
  expect(fake.calls.filter((call) => call.route === "/clear").map((call) => JSON.parse(call.body ?? "null"))).toEqual([
    { keys: ["gateway_models", "gateway_runtime"] },
  ]);
  // The answer's sizes are shown; nothing stays ticked.
  await expect(cacheRow(root, "gateway_runtime").locator(".rv-cache-size")).toHaveText("12 MB");
  await expect(card.locator(".rv-cache-box:checked")).toHaveCount(0);
  await expect(clear).toBeDisabled();
  await expect(question).toHaveCount(0);

  // A refusal is shown as its message; the ticks go and the sizes are asked again.
  const refusal = "Unknown cache key: '<b>odd</b>'";
  fake.clears.push({ status: 400, body: { error: { message: refusal, type: "invalid_request_error", code: "malformed_request" } } });
  await cacheRow(root, "gateway_runtime").locator(".rv-cache-box").click();
  await clear.click();
  let listed = fake.count("GET", "");
  await question.locator(".rv-caches-yes").click();
  await expect(root.locator(".rv-notice.rv-error")).toContainText(refusal);
  await expect(root.locator(".rv-notice b")).toHaveCount(0);
  await expect.poll(() => fake.count("GET", "")).toBe(listed + 1);
  await expect(card.locator(".rv-cache-box:checked")).toHaveCount(0);
  await expect(card.locator(".rv-caches-outcome")).toHaveCount(0);

  // No answer the page can use: the result is not known, and the sizes are asked again.
  fake.clears.push({ status: 502, body: "gateway gone" });
  await cacheRow(root, "gateway_runtime").locator(".rv-cache-box").click();
  await clear.click();
  listed = fake.count("GET", "");
  await question.locator(".rv-caches-yes").click();
  await expect(card.locator(".rv-caches-outcome.rv-caches-warn")).toHaveText(
    "Clear's result is not known: it may still be running. The sizes were asked again.",
  );
  await expect.poll(() => fake.count("GET", "")).toBe(listed + 1);
  await expect(card.locator(".rv-cache-box:checked")).toHaveCount(0);
  expect(fake.count("POST", "/clear")).toBe(3);
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_33_s19_38_clear_asks_first_lists_what_goes_then_shows_what_was_freed_in_a_browser", async ({ page, gateway }) => {
  await clearAsksFirst(page, async () => ({ opened: await inBrowser(page, gateway), callsFrom: gateway.origin }));
});

test("s20_33_s19_38_clear_asks_first_lists_what_goes_then_shows_what_was_freed_in_workshops_panel", async ({ page, standIn }) => {
  await clearAsksFirst(page, async () => ({ opened: await inPanel(page, standIn), callsFrom: standIn.origin }));
});
