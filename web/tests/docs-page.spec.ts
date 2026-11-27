// The `/docs` page (E-2.4, decisions 512, 520, 521 and 533; the owner's
// approved sketch sketches/settings-api.html): the same view as the API
// screen, alone in its own tab, with no rail, title bar or hardware pills,
// reading only `/openapi.json` and `/admin/schema` with the sign-in cookie
// (no polling); without the cookie, S-20.3's words; "Open in a new tab ↗" on
// the API screen opens it, and is not shown on /docs itself nor inside
// Workshop's panel. Try it works on /docs with the same sign-in, and once
// the cookie is gone it gives the 401 words and signs the page out
// (milestone 17.1).

import type { Page } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import type { TestGateway } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** S-20.3's words in a browser. */
const NOT_SIGNED_IN =
  "This page isn't signed in to the Gateway. Open Settings from the Gateway's tray icon. (After the Gateway restarts, open it again from there.)";

/** Every HTTP method an OpenAPI path item may hold, as api-docs.spec.ts counts them (HEAD included). */
const METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];

/** How many operations the Gateway's own description has, read by the test with the key. */
async function operationCount(gateway: TestGateway): Promise<number> {
  const answer = await fetch(`${gateway.origin}/openapi.json`, { headers: { authorization: `Bearer ${gateway.apiKey}` } });
  expect(answer.status).toBe(200);
  const doc = (await answer.json()) as Json;
  let count = 0;
  for (const item of Object.values(doc["paths"] as Record<string, Json>)) {
    count += Object.keys(item).filter((method) => METHODS.includes(method)).length;
  }
  return count;
}

/** Errors `page` logged or threw, without Chrome's own line for an answer that was a 4xx or 5xx. */
function collect(page: Page): string[] {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error" && !message.text().includes("Failed to load resource")) {
      errors.push(message.text());
    }
  });
  page.on("pageerror", (error) => errors.push(error.message));
  return errors;
}

/** Opens `/docs` in `page` and waits for it to have started. */
async function openDocs(page: Page, gateway: TestGateway): Promise<void> {
  await page.goto(`${gateway.origin}/docs`);
  await expect(page.locator("html")).toHaveAttribute("data-ready", "true");
}

/** Opens the API screen from the rail (decision 533). */
async function openApi(opened: Opened): Promise<Root> {
  const { root } = opened;
  await root.locator(".rv-rail-item", { hasText: "API" }).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/api");
  return root;
}

test("e2_4_docs_shows_the_routes_and_the_settings_reference_alone_in_a_browser", async ({ page, gateway }) => {
  const total = await operationCount(gateway);
  // Signed in through the Settings URL, as after opening Settings from the tray.
  await inBrowser(page, gateway);
  const asked: URL[] = [];
  page.on("request", (request) => asked.push(new URL(request.url())));
  const errors = collect(page);
  await openDocs(page, gateway);
  await expect(page).toHaveTitle("Runvil Gateway API");

  // The view alone: no rail, no title bar, no hardware pills, no button to itself.
  await expect(page.locator(".rv-rail")).toHaveCount(0);
  await expect(page.locator(".rv-titlebar")).toHaveCount(0);
  await expect(page.locator(".rv-pill")).toHaveCount(0);
  await expect(page.locator(".rv-api-newtab")).toHaveCount(0);

  await expect(page.locator(".rv-api-title")).toHaveText("Runvil Gateway API");
  await expect(page.locator(".rv-api-tab")).toHaveText([`Routes ${total}`, "Settings reference"]);
  await expect(page.locator(".rv-api-group").first().locator(".rv-api-op").first()).toBeVisible();
  await page.locator(".rv-api-filter").fill("download");
  await expect(page.locator(".rv-api-count")).toBeVisible();
  await page.locator(".rv-api-tab", { hasText: "Settings reference" }).click();
  await expect(page.locator(".rv-api-section").first()).toBeVisible();
  // The cards open and close; Expand all opens every one (decision 532).
  await page.locator(".rv-api-fold-btn", { hasText: "Expand all" }).click();
  await expect(page.locator('.rv-api-setting[data-key="bind"]').first()).toBeVisible();

  // Only its two reads went out, each once, and nothing is asked again.
  await page.waitForTimeout(3_000);
  // Nothing from another site: every request is the Gateway's own.
  expect(asked.filter((url) => url.origin !== gateway.origin).map(String)).toEqual([]);
  const reads = asked.map((url) => url.pathname).filter((path) => !path.startsWith("/config/") && path !== "/docs");
  expect(reads.sort()).toEqual(["/admin/schema", "/openapi.json"]);
  await expect(page.locator(".rv-notice")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("e2_4_s20_3_docs_without_the_cookie_says_to_open_settings_from_the_tray", async ({ page, gateway }) => {
  const errors = collect(page);
  await openDocs(page, gateway);
  const alert = page.locator(".rv-signed-out");
  await expect(alert).toHaveText(NOT_SIGNED_IN);
  await expect(alert).toHaveAttribute("role", "alert");
  await expect(page.locator(".rv-signed-out")).toHaveCount(1);
  await expect(page.locator(".rv-api-group")).toHaveCount(0);
  await expect(page.locator(".rv-api-title")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("e2_4_open_in_a_new_tab_opens_docs_from_the_api_screen_in_a_browser", async ({ page, gateway }) => {
  const total = await operationCount(gateway);
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const button = root.locator(".rv-api-newtab");
  await expect(button).toHaveText("Open in a new tab ↗");
  await expect(button).toHaveAttribute("href", "/docs");
  await expect(button).toHaveAttribute("target", "_blank");
  const [tab] = await Promise.all([page.waitForEvent("popup"), button.click()]);
  await expect(tab.locator("html")).toHaveAttribute("data-ready", "true");
  expect(new URL(tab.url()).pathname).toBe("/docs");
  await expect(tab.locator(".rv-api-tab")).toHaveText([`Routes ${total}`, "Settings reference"]);
  await expect(tab.locator(".rv-api-newtab")).toHaveCount(0);
  await expect(tab.locator(".rv-notice")).toHaveCount(0);
  await tab.close();
});

test("e2_4_inside_workshops_panel_there_is_no_open_in_a_new_tab", async ({ page, standIn }) => {
  const opened = await inPanel(page, standIn);
  const root = await openApi(opened);
  await expect(root.locator(".rv-api-panel-only")).toBeVisible();
  await expect(root.locator(".rv-api-newtab")).toHaveCount(0);
});

test("e2_4_s20_3_docs_has_try_it_and_without_the_cookie_gives_the_401_words", async ({ page, gateway }) => {
  // Signed in through the Settings URL, as after opening Settings from the tray.
  await inBrowser(page, gateway);
  const errors = collect(page);
  await openDocs(page, gateway);
  await page.locator(".rv-api-filter").fill("get_status");
  const box = page.locator('.rv-api-op[data-key="GET /admin/status"]');
  await box.locator(".rv-api-op-row").click();
  await box.locator(".rv-try-open").click();
  const tryIt = box.locator(".rv-try");
  await expect(tryIt.locator(".rv-try-signin")).toHaveText("Sent with this page's sign-in · no key typed or shown");
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("200 OK");

  // The sign-in cookie is gone (as after the browser was closed): the next Send gives 401.
  await page.context().clearCookies();
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("401 Unauthorized");
  await expect(tryIt.locator(".rv-try-why")).toHaveText(
    "You're not signed in to this page any more, so the Gateway refused it. Open Settings again from the tray, then try again. (No key is asked for here.)",
  );
  // S-20.3: the page is signed out and says so, once.
  await expect(page.locator(".rv-signed-out")).toHaveText(NOT_SIGNED_IN);
  await expect(page.locator(".rv-signed-out")).toHaveCount(1);
  // The alert is the only line at the top: no red notice (decision 546).
  await expect(page.locator(".rv-notice")).toHaveCount(1);
  await expect(page.locator(".rv-notice.rv-error")).toHaveCount(0);
  expect(errors).toEqual([]);
});
