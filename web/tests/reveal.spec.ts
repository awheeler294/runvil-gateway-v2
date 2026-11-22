// "Show in Explorer" in a local model's panel, in both modes (R-72; the
// owner's approved sketch sketches/models-on-computer.html, first view):
// `POST /admin/reveal` with the model's repo, or in a browser its first file
// and name; in Workshop's panel a model without a repo is not offered it,
// since paths are not shown there (S-20.34, S-3.9); a refusal is shown as
// its message (S-20.6). The test answers the routes itself, so nothing ever
// reaches the Gateway's reveal and no file manager is started.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One call the page made: its route under `/admin/`, body and origin. */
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

interface FakeGateway {
  rows: Json[];
  /** The next answers to `POST /admin/reveal`, in order. */
  readonly reveals: Reply[];
  readonly calls: Call[];
  sent(): unknown[];
}

const ROUTES = ["library", "model-info", "library/remove-preview", "reveal"];
const GB = 1e9;
const QWEN = "Qwen/Qwen3-4B-GGUF:Q4_K_M";
const FILE = "D:\\AI\\models\\my-finetune.gguf";

/** A library row (S-9.7). */
function libraryRow(name: string, more: Json = {}): Json {
  return {
    name,
    title: name,
    author: "Qwen",
    quant: "Q4_K_M",
    repo: null,
    downloaded: true,
    size_bytes: 2.5 * GB,
    location: "gateway",
    removable: true,
    files: [""],
    added_by: "download",
    state: "unloaded",
    error: null,
    loaded: false,
    reload_required: false,
    memory_warning: null,
    ...more,
  };
}

async function fakeGateway(page: Page): Promise<FakeGateway> {
  const fake: FakeGateway = {
    rows: [],
    reveals: [],
    calls: [],
    sent: () => fake.calls.filter((call) => call.route === "reveal").map((call) => JSON.parse(call.body ?? "null")),
  };
  await page.route(
    (url) => ROUTES.some((route) => url.pathname.endsWith(`/admin/${route}`)),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const name = url.pathname.slice(url.pathname.indexOf("/admin/") + "/admin/".length);
      fake.calls.push({ method: request.method(), route: name, body: request.postData(), origin: url.origin });
      const reply: Reply =
        name === "library"
          ? { status: 200, body: { models: fake.rows } }
          : name === "library/remove-preview"
            ? { status: 200, body: { repo: "Qwen/Qwen3-4B-GGUF", version: "Q4_K_M", freed_bytes: 2.5 * GB } }
            : name === "reveal"
              ? (fake.reveals.shift() ?? { status: 500, body: { error: { message: "no answer set", type: "server_error", code: "reveal_error" } } })
              : { status: 200, body: { model: name, vision: false, embedding: false, native_context: null } };
      await route.fulfill({ status: reply.status, contentType: "application/json", body: JSON.stringify(reply.body) });
    },
  );
  return fake;
}

const details = (root: Root) => root.locator(".rv-local-details");
const rows = (root: Root) => root.locator(".rv-local-row");

/** The page's errors, without Chrome's own line for an answer the test made a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

/** Checks the repo form, then (`byFile`) the path form or its absence. */
async function showInExplorer(page: Page, open: () => Promise<Opened>, callsFrom: string, byFile: boolean): Promise<void> {
  const fake = await fakeGateway(page);
  fake.rows = [
    libraryRow(QWEN, { title: "Qwen3-4B-GGUF", repo: QWEN }),
    libraryRow("my-finetune", { removable: false, added_by: "scan", files: [byFile ? FILE : ""] }),
  ];
  const opened = await open();
  const { root } = opened;
  const panel = details(root);
  const reveal = panel.locator(".rv-local-reveal");
  const said = panel.locator(".rv-local-revealed");
  await expect(reveal).toHaveText("Show in Explorer");
  await expect(said).toBeHidden();
  fake.reveals.push({ status: 200, body: { path: "C:\\Users\\you\\.runvil\\models\\qwen3-4b-q4_k_m.gguf" } });
  await reveal.click();
  await expect(said).toHaveText("File Explorer opened at the model’s file.");
  expect(fake.sent()).toEqual([{ model: QWEN }]);

  await rows(root).nth(1).locator(".rv-local-pick").click();
  await expect(panel.locator(".rv-local-d-title")).toHaveText("my-finetune");
  await expect(said).toBeHidden();
  if (byFile) {
    const refusal = "A network or device path can't be opened: only files on this computer's <b>drives</b> may be.";
    fake.reveals.push({ status: 403, body: { error: { message: refusal, type: "authentication_error", code: "not_revealable" } } });
    await reveal.click();
    await expect(root.locator(".rv-notice")).toContainText(refusal);
    await expect(root.locator(".rv-notice b")).toHaveCount(0);
    await expect(said).toBeHidden();
    expect(fake.sent()).toEqual([{ model: QWEN }, { path: FILE, model: "my-finetune" }]);
    await expect(reveal).toBeEnabled();
  } else {
    // Workshop's panel shows no paths, so a model without a repo has none.
    await expect(reveal).toBeHidden();
    expect(fake.sent()).toEqual([{ model: QWEN }]);
  }
  for (const call of fake.calls) {
    expect(call.origin, `${call.method} ${call.route}`).toBe(callsFrom);
  }
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_34_s19_31_show_in_explorer_sends_the_repo_or_the_first_file_and_shows_a_refusal_in_a_browser", async ({ page, gateway }) => {
  await showInExplorer(page, () => inBrowser(page, gateway), gateway.origin, true);
});

test("s20_34_s3_9_show_in_explorer_sends_the_repo_and_is_not_offered_by_path_in_workshops_panel", async ({ page, standIn }) => {
  await showInExplorer(page, () => inPanel(page, standIn), standIn.origin, false);
});
