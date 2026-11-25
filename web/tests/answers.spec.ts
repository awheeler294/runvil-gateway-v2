// What the page does with the Gateway's answers, in both modes (R-72): the
// hardware pills (S-20.8), the notices and banner (S-20.6), the "not signed
// in" message (S-20.3), and asking only while showing (S-20.5). The page's
// timers run on Playwright's clock; its calls to `/admin/system` are
// answered by the test where it says so, else by the Gateway.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, inBrowser, inPanel, pills } from "./harness/open.ts";

/** An answer the test gives in place of the Gateway's, or a call whose
 * answer never comes. */
type Planned = { status: number; contentType?: string; body: string } | "lost";

/** The page's calls to `/admin/system`, answered from a plan. */
interface Calls {
  /** Answers the next calls with these, in order. */
  plan(...answers: Planned[]): void;
  /**
   * From now on every call finds no Gateway (`true`), or reaches it again
   * (`false`). The test switches it, not the first `/admin/system` call to
   * arrive: a call asked just before that one could otherwise be answered
   * after it, and that answer rightly takes the banner away (S-20.6: it
   * stays "until an answer arrives").
   */
  down(gone: boolean): void;
  /** How many calls the page made so far. */
  count(): number;
  /** Ends the calls held as lost. */
  release(): Promise<void>;
}

/**
 * Answers the page's `/admin/system` calls (direct, or through the
 * stand-in). The Local screen's list (`/admin/library`, S-20.9), the
 * downloads list (`/admin/downloads`, S-20.8: the downloads bar asks it in
 * a browser; the panel asks it only while a download runs) and the changes
 * bar's dirty check (`/admin/config-dirty`, S-20.21) are answered empty.
 * While the Gateway is down, every one of them finds no Gateway: an answer
 * to any of them would rightly take the banner away (S-20.6).
 */
async function calls(page: Page): Promise<Calls> {
  const planned: Planned[] = [];
  let count = 0;
  let down = false;
  const held: Route[] = [];
  await page.route("**/admin/system", async (route: Route) => {
    count += 1;
    if (down) {
      await route.abort("connectionrefused");
      return;
    }
    const next = planned.shift();
    if (next === undefined) {
      await route.fallback();
    } else if (next === "lost") {
      held.push(route);
    } else {
      await route.fulfill({ status: next.status, contentType: next.contentType ?? "application/json", body: next.body });
    }
  });
  for (const [path, empty] of [
    ["**/admin/library", { models: [] }],
    ["**/admin/downloads", { downloads: [] }],
    ["**/admin/config-dirty", { dirty: false, files: [], sections: [], revision: "r1" }],
  ] as const) {
    await page.route(path, async (route: Route) => {
      if (down) {
        await route.abort("connectionrefused");
      } else {
        await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(empty) });
      }
    });
  }
  return {
    plan: (...answers) => planned.push(...answers),
    down: (gone) => {
      down = gone;
    },
    count: () => count,
    release: async () => {
      for (const route of held.splice(0)) {
        await route.abort("connectionaborted").catch(() => undefined);
      }
    },
  };
}

const GIB = 1024 ** 3;

/** A whole `/admin/system` answer with a card. */
const WITH_CARD = JSON.stringify({
  cpu: { logical_cores: 16, physical_cores: 8 },
  ram: { total_bytes: 15.5 * GIB, free_bytes: 4 * GIB },
  disk: { path: "", total_gb: 999.99, free_gb: 230.0, percent_used: 77 },
  gpu_backend: "vulkan",
  gpu_source: "list-devices",
  gpu_note: null,
  gpus: [{ index: 0, device: "Vulkan0", vendor: "intel", backend: "vulkan", name: "Card", total_bytes: 8.5 * GIB, free_bytes: GIB, integrated: null }],
  hub: "huggingface",
});

/** One that leaves every value out. */
const LEAVES_OUT = JSON.stringify({ cpu: { logical_cores: null, physical_cores: null }, ram: null, disk: { free_gb: null } });

/** Moves the page's clock on by the pills' 15 seconds. */
async function nextAsk(page: Page, ms = 15_000): Promise<void> {
  await page.clock.runFor(ms);
}

async function pillsShowAndKeep(page: Page, open: () => Promise<Opened>): Promise<void> {
  await page.clock.install();
  const answers = await calls(page);
  answers.plan({ status: 200, body: WITH_CARD });
  const { root } = await open();
  await expect.poll(async () => (await pills(root)).values).toEqual(["8.5 GiB", "15.5 GiB", "214 GiB", "8/16"]);
  expect(answers.count(), "the four pills ask once together").toBe(1);
  answers.plan({ status: 200, body: LEAVES_OUT });
  await nextAsk(page);
  await expect.poll(() => answers.count()).toBe(2);
  expect((await pills(root)).values, "a value left out keeps the last one").toEqual(["8.5 GiB", "15.5 GiB", "214 GiB", "8/16"]);
  answers.plan({ status: 200, body: JSON.stringify({ ...JSON.parse(WITH_CARD), gpus: [] }) });
  await nextAsk(page);
  await expect.poll(async () => (await pills(root)).values[0]).toBe("—");
  await expect(root.locator(".rv-pill").first()).not.toHaveAttribute("contenteditable");
  await expect(root.locator(".rv-titlebar input")).toHaveCount(0);
}

test("s20_8_the_pills_show_the_first_card_and_keep_values_an_answer_leaves_out_in_a_browser", async ({ page, gateway }) => {
  await pillsShowAndKeep(page, () => inBrowser(page, gateway));
});

test("s20_8_the_pills_show_the_first_card_and_keep_values_an_answer_leaves_out_in_workshops_panel", async ({ page, standIn }) => {
  await pillsShowAndKeep(page, () => inPanel(page, standIn));
});

async function errorsAreShown(page: Page, open: () => Promise<Opened>): Promise<void> {
  await page.clock.install();
  const answers = await calls(page);
  const markup = "Model <b>x</b> failed <img src=x>";
  answers.plan({ status: 500, body: JSON.stringify({ error: { message: markup, type: "server_error", code: "x" } }) });
  const { root } = await open();
  const notices = root.locator(".rv-notice");
  await expect(notices).toHaveCount(1);
  await expect(notices.first()).toHaveAttribute("role", "alert");
  await expect(notices.first().locator(".rv-notice-text")).toHaveText(markup);
  await expect(notices.locator("b, img"), "outside text is shown as text (R-76)").toHaveCount(0);

  // The same notice again is not shown twice; closing it removes it.
  answers.plan({ status: 500, body: JSON.stringify({ error: { message: markup } }) });
  await nextAsk(page);
  await expect.poll(() => answers.count()).toBe(2);
  await expect(notices).toHaveCount(1);
  await notices.first().locator(".rv-notice-close").click();
  await expect(notices).toHaveCount(0);

  answers.plan({ status: 403, contentType: "text/plain", body: "" });
  await nextAsk(page);
  await expect.poll(() => answers.count()).toBe(3);
  await expect(notices).toHaveText(["The Settings page works only on the computer the Gateway runs on.✕"]);
  await notices.first().locator(".rv-notice-close").click();

  answers.plan({ status: 200, contentType: "text/html", body: "<p>not json</p>" });
  await nextAsk(page);
  await expect.poll(() => answers.count()).toBe(4);
  await expect(notices.locator(".rv-notice-text")).toHaveText(["The Gateway sent an answer this page can't read (200)."]);
  await notices.first().locator(".rv-notice-close").click();

  // No answer: the banner stays until an answer arrives, asking every 5 s.
  expect((await pills(root)).values, "no answer to show yet").toEqual(["…", "…", "…", "…"]);
  answers.down(true);
  await nextAsk(page);
  await expect.poll(() => answers.count()).toBe(5);
  const banner = root.locator(".rv-unreachable");
  await expect(banner).toHaveText("Can't reach the Gateway. Is it running?");
  await expect(banner).toHaveAttribute("role", "alert");
  const lost = answers.count();
  await nextAsk(page, 5_000);
  await expect.poll(() => answers.count()).toBe(lost + 1);
  await expect(banner).toHaveCount(1);
  answers.down(false);
  await nextAsk(page, 5_000);
  await expect.poll(() => answers.count()).toBe(lost + 2);
  await expect(banner).toHaveCount(0);
  await expect.poll(async () => (await pills(root)).values).not.toContain("…");
  expect(answers.count(), "one call at a time for the four pills").toBe(7);
  await expect(notices).toHaveCount(0);
}

test("s20_6_r76_errors_show_as_text_notices_and_a_lost_gateway_as_a_banner_in_a_browser", async ({ page, gateway }) => {
  await errorsAreShown(page, () => inBrowser(page, gateway));
});

test("s20_6_r76_errors_show_as_text_notices_and_a_lost_gateway_as_a_banner_in_workshops_panel", async ({ page, standIn }) => {
  await errorsAreShown(page, () => inPanel(page, standIn));
});

/** Checks the one alert and that nothing more is asked or reloaded. */
async function stopsAsking(page: Page, opened: Opened, answers: Calls, text: string): Promise<void> {
  const alert = opened.root.locator(".rv-signed-out");
  await expect(alert).toHaveText(text);
  await expect(alert).toHaveAttribute("role", "alert");
  const url = opened.frame().url();
  await nextAsk(page, 60_000);
  // Long enough for any call fired by the clock to reach the test.
  await page.waitForTimeout(500);
  expect(answers.count(), "nothing more is asked").toBe(1);
  expect(opened.frame().url(), "the page does not reload itself").toBe(url);
  await expect(opened.root.locator(".rv-notice")).toHaveCount(1);
}

test("s20_3_a_page_not_signed_in_says_so_once_and_stops_asking_in_a_browser", async ({ page, gateway }) => {
  await page.clock.install();
  const answers = await calls(page);
  await page.goto(`${gateway.origin}/config/`);
  const opened: Opened = { root: page, frame: () => page.mainFrame(), errors: [] };
  await stopsAsking(
    page,
    opened,
    answers,
    "This page isn't signed in to the Gateway. Open Settings from the Gateway's tray icon. " +
      "(After the Gateway restarts, open it again from there.)",
  );
});

test("s20_3_a_refused_workshop_key_is_said_once_and_the_page_stops_asking_in_workshops_panel", async ({ page, standIn }) => {
  await page.clock.install();
  const answers = await calls(page);
  answers.plan({ status: 401, body: JSON.stringify({ error: { message: "Invalid API key", code: "unauthorized" } }) });
  const opened = await inPanel(page, standIn);
  await stopsAsking(page, opened, answers, "Workshop's key for the Gateway was refused.");
});

async function asksOnlyWhileShowing(page: Page, open: () => Promise<Opened>): Promise<void> {
  await page.clock.install();
  const answers = await calls(page);
  const opened = await open();
  await expect.poll(() => answers.count()).toBe(1);
  const setShowing = (showing: boolean): Promise<void> =>
    opened.frame().evaluate((visible) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (visible ? "visible" : "hidden") });
      document.dispatchEvent(new Event("visibilitychange"));
    }, showing);
  await setShowing(false);
  await nextAsk(page, 60_000);
  // Long enough for any call fired by the clock to reach the test.
  await page.waitForTimeout(500);
  expect(answers.count(), "nothing is asked while hidden").toBe(1);
  await setShowing(true);
  await expect.poll(() => answers.count(), "asked again once showing").toBe(2);
}

test("s20_5_s20_8_the_pills_ask_again_only_while_the_page_is_showing_in_a_browser", async ({ page, gateway }) => {
  await asksOnlyWhileShowing(page, () => inBrowser(page, gateway));
});

test("s20_5_s20_8_the_pills_ask_again_only_while_the_page_is_showing_in_workshops_panel", async ({ page, standIn }) => {
  await asksOnlyWhileShowing(page, () => inPanel(page, standIn));
});

async function aLostReplyIsNotWaitedFor(page: Page, open: () => Promise<Opened>): Promise<void> {
  await page.clock.install();
  const answers = await calls(page);
  answers.plan("lost");
  const { root } = await open();
  await expect.poll(() => answers.count()).toBe(1);
  expect((await pills(root)).values).toEqual(["…", "…", "…", "…"]);
  await nextAsk(page);
  await expect.poll(() => answers.count(), "the next ask goes out").toBe(2);
  await expect.poll(async () => (await pills(root)).values).not.toContain("…");
  await answers.release();
}

test("s20_8_a_reply_that_never_comes_does_not_stop_the_pills_asking_in_a_browser", async ({ page, gateway }) => {
  await aLostReplyIsNotWaitedFor(page, () => inBrowser(page, gateway));
});

test("s20_8_a_reply_that_never_comes_does_not_stop_the_pills_asking_in_workshops_panel", async ({ page, standIn }) => {
  await aLostReplyIsNotWaitedFor(page, () => inPanel(page, standIn));
});
