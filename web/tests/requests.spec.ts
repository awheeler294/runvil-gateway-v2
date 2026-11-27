// The Logs screen's Requests tab (S-21.21 to S-21.23 on the page) and the
// "Open its log" links from errors (decision 538; the owner's approved
// sketch sketches/logs.html), with a real test Gateway. The test sends
// chats itself; a chat to a model the Gateway does not have is refused
// after arrival and recorded with its error (S-21.14). In a browser: the
// tab's count, the status line, the row with the first line of its prompt,
// the row opened with its prompt as text (a prompt's markup never becomes
// page markup), "Clear finished" asking first, and a failed load's "Open
// its log" from Local and from a Requests row choosing that model's log
// with the lines its error quotes marked red. The Local list is stood in
// for (`/admin/library`) so a model can be "failed", and so is the monitor
// in the test of a row whose own error is that failed load; the logs are
// the Gateway's own. Inside Workshop's panel: only the one
// line, and the monitor never asked (it answers the sign-in cookie only,
// S-21.2).

import { writeFileSync } from "node:fs";
import { join } from "node:path";

import type { Page } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import type { TestGateway } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

/** The model that "failed to load", and its model server log. */
const FAILED = "requests-spec-model";
const FAILED_LOG = `llama-${FAILED}-52011.log`;

/** The lines its error quotes, as its log has them. */
const QUOTED = ["ggml_backend_cuda_buffer_type_alloc_buffer: cudaMalloc failed: out of memory", "main: exiting due to model loading error"];

/** Its error, as the Gateway words a load that failed (S-1.10). */
const LOAD_ERROR = `model "${FAILED}": llama-server exited during load (exit code: 1). Last output:\n${QUOTED.join("\n")}`;

/** A question with markup, which must stay text. */
const MARKUP = "What is <img src=x onerror=alert(1)> here?";

/** Sends a chat from the test itself, as a program with the key would. */
async function chat(gateway: TestGateway, model: string, user: string): Promise<number> {
  const answer = await fetch(`${gateway.origin}/v1/chat/completions`, {
    method: "POST",
    headers: { authorization: `Bearer ${gateway.apiKey}`, "content-type": "application/json" },
    body: JSON.stringify({ model, messages: [{ role: "system", content: "Answer briefly." }, { role: "user", content: user }] }),
  });
  await answer.text();
  return answer.status;
}

/** Writes the failed model's log into the test Gateway's logs folder. */
function writeModelLog(gateway: TestGateway): void {
  writeFileSync(
    join(gateway.root, "home", ".runvil", "logs", FAILED_LOG),
    ["# C:\\llama\\llama-server.exe --port 52011 --metrics", "llama_model_loader: loaded meta data with 32 key-value pairs", ...QUOTED, ""].join("\n"),
  );
}

/** Stands in for the Local list (and its details): one model, failed with `LOAD_ERROR`. */
async function failedLibrary(page: Page): Promise<void> {
  await page.route((url) => url.pathname === "/admin/model-info", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ vision: false, native_context: null }) }));
  await page.route("**/admin/library", (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({
        models: [
          {
            name: FAILED,
            title: FAILED,
            author: "Test",
            quant: "Q4_K_M",
            repo: null,
            downloaded: true,
            size_bytes: 2.5e9,
            location: "gateway",
            removable: false,
            files: [""],
            added_by: "config",
            state: "failed",
            error: LOAD_ERROR,
            loaded: false,
            reload_required: false,
          },
        ],
      }),
    }),
  );
}

/** Opens the Logs screen from the rail, then its Requests tab. */
async function openRequests(opened: Opened): Promise<Root> {
  const { root } = opened;
  await root.locator(".rv-rail-item", { hasText: "Logs" }).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/logs");
  await expect(root.locator(".rv-logs-tab")).toHaveText([/^Logs$/, /^Requests/]);
  await root.locator(".rv-logs-tab", { hasText: "Requests" }).click();
  await expect(root.locator(".rv-logs-tab.rv-on")).toHaveText(/^Requests/);
  return root;
}

test("s21_21_s21_22_the_requests_tab_lists_a_recorded_chat_and_opens_it_as_text", async ({ page, gateway }) => {
  expect(await chat(gateway, "no-such-model", MARKUP)).toBe(404);
  const opened = await inBrowser(page, gateway);
  const root = await openRequests(opened);
  await expect(root.locator(".rv-logs-note")).toHaveText(
    "See what the Gateway and its model servers wrote, for example why a model failed to load, and the recent chats sent to the Gateway.",
  );
  await expect(root.locator(".rv-logs-tab", { hasText: "Requests" })).toHaveText("Requests 1");
  await expect(root.locator(".rv-req-recording")).toHaveText("Recording: on");
  await expect(root.locator(".rv-req-model")).toHaveText("No model loaded");
  const row = root.locator(".rv-req-row");
  await expect(row).toHaveCount(1);
  await expect(row.locator(".rv-req-m")).toHaveText(`no-such-modeluser: ${MARKUP}`);
  await expect(row.locator(".rv-req-prev"), "the first line of the prompt: the user's").toHaveText(`user: ${MARKUP}`);
  await expect(row.locator(".rv-req-st")).toHaveText("Failed");
  await expect(row.locator("td").nth(3)).toHaveText("A program with the key");
  await row.click();
  const detail = root.locator(".rv-req-detail");
  await expect(detail.locator(".rv-req-prompt")).toHaveText(`system: Answer briefly.\n\nuser: ${MARKUP}`);
  await expect(detail.locator(".rv-req-err-text")).toContainText("no-such-model");
  await expect(detail.locator(".rv-req-log"), "an unknown model is not a failed load").toHaveCount(0);
  await expect(detail.locator(".rv-req-reply")).toHaveText("(no reply)");
  await expect(root.locator(".rv-req-detail img"), "no markup from a prompt").toHaveCount(0);
  await expect(root.locator(".rv-req-privacy")).toContainText("kept in memory only");
  // A second chat arrives meanwhile: the list reads again by itself.
  expect(await chat(gateway, "another-missing-model", "second")).toBe(404);
  await expect(root.locator(".rv-req-row")).toHaveCount(2, { timeout: 10_000 });
  await expect(root.locator(".rv-logs-tab", { hasText: "Requests" })).toHaveText("Requests 2");
  expect(await page.content()).not.toContain(gateway.apiKey);
  expect(opened.errors).toEqual([]);
});

test("s21_23_clear_finished_asks_first_in_the_page", async ({ page, gateway }) => {
  expect(await chat(gateway, "no-such-model", "hello")).toBe(404);
  const opened = await inBrowser(page, gateway);
  const root = await openRequests(opened);
  await expect(root.locator(".rv-req-row")).toHaveCount(1);
  await root.locator(".rv-req-clear").click();
  await expect(root.locator(".rv-req-question")).toHaveText(
    "Clear the 1 finished request? Its prompt and reply are gone for good. Requests still running stay.",
  );
  await root.locator(".rv-req-no").click();
  await expect(root.locator(".rv-req-question")).toHaveCount(0);
  await expect(root.locator(".rv-req-row")).toHaveCount(1);
  await root.locator(".rv-req-clear").click();
  await root.locator(".rv-req-yes").click();
  await expect(root.locator(".rv-req-empty")).toHaveText("No requests recorded yet.");
  await expect(root.locator(".rv-logs-tab", { hasText: "Requests" })).toHaveText("Requests 0");
  expect(opened.errors).toEqual([]);
});

test("s20_36_a_failed_loads_open_its_log_from_local_marks_the_quoted_lines", async ({ page, gateway }) => {
  writeModelLog(gateway);
  await failedLibrary(page);
  const opened = await inBrowser(page, gateway);
  const { root } = opened;
  await root.locator(".rv-local-row").first().locator(".rv-local-pick").click();
  await expect(root.locator(".rv-local-error")).toContainText("llama-server exited during load");
  await root.locator(".rv-local-log-link").click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/logs");
  await expect(root.locator(".rv-logs-tab.rv-on")).toHaveText("Logs");
  await expect(root.locator(".rv-logs-src.rv-on .rv-logs-nm")).toHaveText(FAILED_LOG);
  const marked = root.locator(".rv-logs-ln.rv-logs-hl");
  await expect(marked).toHaveCount(2);
  await expect(marked.nth(0)).toContainText(QUOTED[0] ?? "");
  await expect(marked.nth(1)).toContainText(QUOTED[1] ?? "");
  await expect(root.locator(".rv-logs-switch")).toHaveAttribute("aria-pressed", "false");
  expect(opened.errors).toEqual([]);
});

/**
 * Stands in for the monitor with two error rows of `FAILED`: one whose
 * own error is its failed load (a chat that waited for that load), and
 * one that is not a load failure.
 */
async function failedRow(page: Page): Promise<void> {
  const row = {
    id: "mon-0123456789abcdef0123456789abcdef",
    route: "/v1/chat/completions",
    method: "POST",
    model: FAILED,
    with_key: true,
    kind: "request",
    status: "error",
    started_at: Date.now() / 1000 - 10,
    updated_at: Date.now() / 1000 - 3,
    finished_at: Date.now() / 1000 - 3,
    duration_ms: 6900,
    prompt_preview: "user: hello",
    reply_preview: "",
    prompt_truncated: false,
    reply_truncated: false,
    prompt_tokens: null,
    completion_tokens: null,
    total_tokens: null,
    tokens_per_second: null,
    prompt_tokens_per_second: null,
    decode_ms: null,
    first_token_ms: null,
    stop_reason: null,
    error: LOAD_ERROR,
  };
  const other = { ...row, id: "mon-fedcba9876543210fedcba9876543210", error: "The model server took too long to send its first word." };
  const json = (body: unknown) => ({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(
    (url) => url.pathname === "/admin/requests",
    (route) =>
      route.fulfill(
        json({ status: "idle", server_time: Date.now() / 1000, active_model: null, context_length: null, active_requests: 0, queue: null, enabled: true, entries: [row, other] }),
      ),
  );
  await page.route(
    (url) => url.pathname.startsWith("/admin/requests/"),
    (route) => {
      const id = decodeURIComponent(new URL(route.request().url()).pathname.slice("/admin/requests/".length));
      return route.fulfill(json({ ...(id === other.id ? other : row), reply: "", prompt: "user: hello" }));
    },
  );
}

test("s20_36_a_requests_row_whose_own_error_is_its_models_failed_load_opens_its_log", async ({ page, gateway }) => {
  writeModelLog(gateway);
  await failedLibrary(page);
  await failedRow(page);
  const opened = await inBrowser(page, gateway);
  const root = await openRequests(opened);
  // Another error of the same model that is not a load failure: no link.
  await root.locator(".rv-req-row").nth(1).click();
  await expect(root.locator(".rv-req-detail .rv-req-err-text")).toHaveText("The model server took too long to send its first word.");
  await expect(root.locator(".rv-req-detail .rv-req-log")).toHaveCount(0);
  await root.locator(".rv-req-row").first().click();
  const link = root.locator(".rv-req-detail .rv-req-log");
  await expect(link).toHaveText("Open its log");
  await link.click();
  await expect(root.locator(".rv-logs-tab.rv-on")).toHaveText("Logs");
  await expect(root.locator(".rv-logs-src.rv-on .rv-logs-nm")).toHaveText(FAILED_LOG);
  await expect(root.locator(".rv-logs-ln.rv-logs-hl")).toHaveCount(2);
  expect(opened.errors).toEqual([]);
});

test("s21_2_s20_36_inside_workshops_panel_the_requests_tab_shows_only_the_line_and_asks_nothing", async ({ page, standIn }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (path.includes("/admin/requests") || path.includes("/admin/logs")) {
      asked.push(path);
    }
  });
  const opened = await inPanel(page, standIn);
  const root = await openRequests(opened);
  await expect(root.locator(".rv-logs-tab", { hasText: "Requests" })).toHaveText("Requests");
  await expect(root.locator(".rv-logs-tab-requests .rv-logs-panel-only")).toHaveText(
    "Logs and requests can only be read with the page opened in a browser: open Settings from the tray.",
  );
  await expect(root.locator(".rv-req-row")).toHaveCount(0);
  // Long enough for a call to have gone out, had one been made.
  await page.waitForTimeout(500);
  expect(asked).toEqual([]);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(opened.errors).toEqual([]);
});
