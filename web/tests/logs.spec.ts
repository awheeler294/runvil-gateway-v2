// The Logs screen (`#/logs`, S-20.36, S-20.7's Logs rail entry; the owner's
// approved sketch sketches/logs.html, decisions 533, 538, 575 and 578),
// with a real test Gateway whose logs folder gets a model server log written
// by the test. In a browser: "Logs" in the rail between Remote and API; the
// list in its two groups, the model server log chosen first; its numbered
// lines, the command line set apart, an error red and the key hidden as the
// `<redacted>` chip (the key itself nowhere on the page); another log
// chosen; Follow adding a line written meanwhile; Export logs saving the
// Gateway's ZIP under its own name, and the Gateway's message when an export
// already runs. Inside Workshop's panel: only the one line, and no log route
// asked for (the log routes answer the sign-in cookie only, S-21.2).

import { appendFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test } from "./harness/fixtures.ts";
import type { TestGateway } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

/** A key on the model server's command line, which must never reach the page. */
const KEY = "logs-spec-key-0123456789abcdef0123456789";

/** The model server log the test writes. */
const LLAMA_LOG = "llama-logs-spec-model-52011.log";

/** Writes a model server log into the test Gateway's logs folder; gives its path. */
function writeModelLog(gateway: TestGateway): string {
  const file = join(gateway.root, "home", ".runvil", "logs", LLAMA_LOG);
  writeFileSync(
    file,
    [
      `# C:\\llama\\llama-server.exe --port 52011 --api-key ${KEY} --metrics`,
      "llama_model_loader: loaded meta data with 32 key-value pairs",
      "ggml_backend_cuda_buffer_type_alloc_buffer: cudaMalloc failed: out of memory",
      "main: exiting due to model loading error",
      "",
    ].join("\n"),
  );
  return file;
}

/** Opens the Logs screen from the rail. */
async function openLogs(opened: Opened): Promise<Root> {
  const { root } = opened;
  await expect(root.locator(".rv-rail-item .rv-rail-label")).toHaveText(["Local", "Remote", "Profiles", "Logs", "API", "Settings"]);
  await expect(root.locator(".rv-rail-item", { hasText: "Logs" }).locator(".rv-rail-icon")).toHaveText("☰");
  await root.locator(".rv-rail-item", { hasText: "Logs" }).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/logs");
  await expect(root.locator(".rv-screen-name")).toHaveText("Logs");
  await expect(root.locator(".rv-rail-item.rv-active .rv-rail-label")).toHaveText("Logs");
  await expect(root.locator(".rv-logs-title")).toHaveText("Logs");
  return root;
}

test("s20_36_s20_7_the_logs_screen_lists_the_logs_and_shows_the_chosen_one_with_keys_hidden", async ({ page, gateway }) => {
  writeModelLog(gateway);
  const opened = await inBrowser(page, gateway);
  const root = await openLogs(opened);
  await expect(root.locator(".rv-logs-src-h")).toHaveText(["Model servers (newest first)", "The Gateway (this run, then earlier runs)"]);
  const names = root.locator(".rv-logs-src .rv-logs-nm");
  await expect(names.first()).toHaveText(LLAMA_LOG);
  await expect(names).toContainText(["gateway.log"]);
  await expect(root.locator(".rv-logs-src.rv-on .rv-logs-nm")).toHaveText(LLAMA_LOG);
  await expect(root.locator(".rv-logs-src", { hasText: "gateway.log" }).first().locator(".rv-logs-run")).toHaveText("this run");
  await expect(root.locator(".rv-logs-folder")).toContainText(join(".runvil", "logs"));
  await expect(root.locator(".rv-logs-path")).toContainText(join(".runvil", "logs", LLAMA_LOG));
  // The lines: numbered, the command line set apart, the error red, the key hidden.
  const lines = root.locator(".rv-logs-ln");
  await expect(lines).toHaveCount(4);
  await expect(lines.nth(0)).toHaveClass(/rv-logs-cmd/);
  await expect(lines.nth(0).locator(".rv-logs-no")).toHaveText("1");
  await expect(lines.nth(0).locator(".rv-logs-red")).toHaveText("<redacted>");
  await expect(lines.nth(2)).toHaveClass(/rv-logs-err/);
  expect(await page.content()).not.toContain(KEY);
  await expect(root.locator(".rv-logs-foot-text")).toHaveText("Follow is off: this is the log as it was when you opened it.");
  // The Gateway's own log, chosen.
  await root.locator(".rv-logs-src", { hasText: "gateway.log" }).first().click();
  await expect(root.locator(".rv-logs-src.rv-on .rv-logs-nm")).toHaveText("gateway.log");
  await expect(root.locator(".rv-logs-path")).toContainText(join(".runvil", "logs", "gateway.log"));
  await expect(root.locator(".rv-logs-ln").first()).toBeVisible();
  expect(await page.content()).not.toContain(gateway.apiKey);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(opened.errors).toEqual([]);
});

test("s20_36_s21_7_follow_adds_the_lines_written_meanwhile", async ({ page, gateway }) => {
  const file = writeModelLog(gateway);
  const opened = await inBrowser(page, gateway);
  const root = await openLogs(opened);
  await expect(root.locator(".rv-logs-ln")).toHaveCount(4);
  await root.locator(".rv-logs-switch").click();
  await expect(root.locator(".rv-logs-switch")).toHaveAttribute("aria-pressed", "true");
  // Nothing runs this model server: Follow says so, and still reads.
  await expect(root.locator(".rv-logs-foot-text")).toHaveText("Following, but nothing writes to this log any more.");
  appendFileSync(file, `srv  log_server_r: request: POST /v1/chat/completions --api-key ${KEY}\n`);
  await expect(root.locator(".rv-logs-ln")).toHaveCount(5, { timeout: 10_000 });
  await expect(root.locator(".rv-logs-ln").nth(4)).toContainText("POST /v1/chat/completions");
  await expect(root.locator(".rv-logs-ln").nth(4).locator(".rv-logs-red")).toHaveText("<redacted>");
  expect(await page.content()).not.toContain(KEY);
  await root.locator(".rv-logs-switch").click();
  await expect(root.locator(".rv-logs-foot-text")).toHaveText("Follow is off: this is the log as it was when you opened it.");
  expect(opened.errors).toEqual([]);
});

test("s20_36_s21_10_export_logs_saves_the_gateways_zip_and_shows_its_message_when_one_runs", async ({ page, gateway }) => {
  writeModelLog(gateway);
  // The page's save is caught before the browser writes anything to disk:
  // the link's file name and address are kept for the test instead.
  await page.addInitScript(() => {
    const made = URL.createObjectURL.bind(URL);
    URL.createObjectURL = (file: Blob | MediaSource): string => {
      Reflect.set(window, "rvBlob", file);
      return made(file);
    };
    const own = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function click(this: HTMLAnchorElement): void {
      if (this.download !== "") {
        Reflect.set(window, "rvSaved", { name: this.download, href: this.href });
        return;
      }
      own.call(this);
    };
  });
  const opened = await inBrowser(page, gateway);
  const root = await openLogs(opened);
  await root.locator(".rv-logs-export").click();
  const savedName = () => page.evaluate(() => (Reflect.get(window, "rvSaved") as { name: string } | undefined)?.name ?? "");
  await expect.poll(savedName).toMatch(/^runvil-gateway-logs-\d{8}-\d{6}\.zip$/);
  const name = await savedName();
  // The file is the Gateway's ZIP: it starts with "PK".
  const start = await page.evaluate(async () => {
    const file = Reflect.get(window, "rvBlob") as Blob;
    const bytes = new Uint8Array(await file.arrayBuffer());
    return [bytes[0], bytes[1]];
  });
  expect(start).toEqual([0x50, 0x4b]);
  await expect(root.locator(".rv-logs-notice.rv-ok")).toContainText(`Saved ${name} (`);
  await root.locator(".rv-logs-close").click();
  await expect(root.locator(".rv-logs-notice")).toBeHidden();
  // Another export already running: the Gateway's 429 answer (stood in here) as text.
  await page.route("**/admin/logs/export", (route) =>
    route.fulfill({
      status: 429,
      contentType: "application/json",
      body: JSON.stringify({ error: { message: "A log export is already running. Wait for it to finish and try again.", type: "rate_limit_error", code: "log_export_running" } }),
    }),
  );
  await root.locator(".rv-logs-export").click();
  await expect(root.locator(".rv-logs-notice.rv-err")).toHaveText(/A log export is already running\. Wait for it to finish and try again\./);
  await expect(root.locator(".rv-logs-export")).toHaveText("Export logs");
  // The browser's own line for that expected 429, once; nothing else.
  expect(opened.errors).toEqual(["Failed to load resource: the server responded with a status of 429 (Too Many Requests)"]);
});

test("s20_36_s20_4_inside_workshops_panel_the_logs_screen_shows_only_the_line_and_asks_for_no_log", async ({ page, standIn }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (path.includes("/admin/logs")) {
      asked.push(path);
    }
  });
  const opened = await inPanel(page, standIn);
  const root = await openLogs(opened);
  await expect(root.locator(".rv-logs-tab-logs .rv-logs-panel-only")).toHaveText(
    "Logs and requests can only be read with the page opened in a browser: open Settings from the tray.",
  );
  await expect(root.locator(".rv-logs-src")).toHaveCount(0);
  await expect(root.locator(".rv-logs-export")).toHaveCount(0);
  // Long enough for a call to have gone out, had one been made.
  await page.waitForTimeout(500);
  expect(asked).toEqual([]);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(opened.errors).toEqual([]);
});
