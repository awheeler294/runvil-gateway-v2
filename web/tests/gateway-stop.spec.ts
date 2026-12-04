// Settings > Gateway (milestone 24.20; S-20.25's Gateway part, S-20.28; the
// owner's approved sketch sketches/stop-button.html), with faked routes so
// the real Gateway is never stopped: the settings list (a changeable row's
// box stages its change, a read-only row says why), then "Stop the Gateway"
// in a box of its own at the bottom: it asks first, Cancel sends nothing, a
// refusal is a red notice and the button stays, an accepted stop shows the
// stopped words and the page asks for nothing more. In Workshop's panel the
// list shows and the Stop box does not, and nothing is sent to /shutdown.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

const entry = (value: unknown, more: Json = {}): Json => ({ value, default: value, source: "default", applies: "next_request", changeable: true, ...more });

const SETTINGS: Json = {
  "server.bind": entry("127.0.0.1:0", { changeable: false, source: "file", applies: "next_start" }),
  "local.max_loaded_models": entry(1, { applies: "next_load" }),
  "hf.base_url": entry("https://huggingface.co", { changeable: false, source: "environment", applies: "next_start" }),
};

interface Fake {
  readonly puts: string[];
  readonly stops: number[];
  /** What `POST /shutdown` answers next: 403 (bare), then 202. */
  answers: number[];
}

async function fakeGateway(page: Page): Promise<Fake> {
  const fake: Fake = { puts: [], stops: [], answers: [403, 202] };
  await page.route(
    (url) => url.pathname.endsWith("/shutdown"),
    async (route: Route) => {
      fake.stops.push(1);
      await route.fulfill({ status: fake.answers.shift() ?? 202, body: "" });
    },
  );
  await page.route(
    (url) => /\/admin\/(config|config-dirty|config-pending)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname;
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      if (request.method() === "PUT") {
        fake.puts.push(request.postData() ?? "");
        await json(200, { staged: ["gateway.toml.next"], revision: "r2" });
      } else if (path.endsWith("/config-dirty")) {
        await json(200, { dirty: false, files: [], sections: [], revision: "r1" });
      } else if (path.endsWith("/config-pending")) {
        await json(200, { pending: false, config: null, changes: [], restart_required: false, file_changed_since_staged: false, revision: "r1" });
      } else {
        await json(200, { revision: "r1", config: { local: { max_loaded_models: 1 } }, settings: SETTINGS });
      }
    },
  );
  return fake;
}

test("s20_25_s20_28_settings_gateway_lists_settings_and_stops_in_a_browser", async ({ page, gateway }) => {
  const fake = await fakeGateway(page);
  const { root } = await inBrowser(page, gateway, "#/settings/gateway");
  await expect(root.locator(".rv-set-item.rv-active")).toHaveText("Gateway");

  // The list: each name with its key small beneath; a box for a changeable row, plain text and the reason for the others.
  await expect(root.locator(".rv-gw-k")).toContainText(["Listen address", "Models loaded at once", "Hugging Face address"]);
  await expect(root.locator(".rv-gw-key")).toHaveText(["server.bind", "local.max_loaded_models", "hf.base_url"]);
  await expect(root.locator(".rv-gw-row").nth(0).locator(".rv-gw-m")).toContainText("Change this by editing gateway.toml.");
  await expect(root.locator(".rv-gw-row").nth(2).locator(".rv-gw-m")).toContainText("Set by an environment variable.");
  await expect(root.locator(".rv-gw-row").nth(1).locator(".rv-gw-m")).toContainText("Takes effect: next load.");
  const box = root.locator('.rv-gw-input[aria-label="local.max_loaded_models"]');
  await box.fill("2");
  await box.press("Tab");
  await expect.poll(() => fake.puts.length).toBe(1);
  expect(JSON.parse(fake.puts[0] ?? "{}")).toMatchObject({ config: { local: { max_loaded_models: 2 } } });

  // Stop: asks first; Cancel sends nothing.
  const stop = root.locator(".rv-gw-stop");
  await expect(stop.locator(".rv-gw-grp")).toHaveText("Stop");
  await stop.locator(".rv-gw-danger").click();
  await expect(stop.locator(".rv-gw-q")).toHaveText("Stop the Gateway? Programs using it lose their models until it is started again.");
  await stop.locator(".rv-gw-no").click();
  await expect(stop.locator(".rv-gw-danger")).toHaveText("Stop the Gateway");
  expect(fake.stops).toHaveLength(0);

  // A refusal: a red notice, the button still usable.
  await stop.locator(".rv-gw-danger").click();
  await stop.locator(".rv-gw-yes").click();
  await expect(stop.locator('.rv-gw-err[role="alert"]')).toHaveText("The Settings page works only on the computer the Gateway runs on.");
  await expect(stop.locator(".rv-gw-danger")).toBeEnabled();
  expect(fake.stops).toHaveLength(1);

  // Accepted: the stopped words, nothing else, and no more calls.
  await stop.locator(".rv-gw-danger").click();
  await stop.locator(".rv-gw-yes").click();
  await expect(root.locator(".rv-gw-stopped")).toHaveText("The Gateway has stopped. Start it again, then open Settings from its tray icon.");
  await expect(root.locator(".rv-gw-stop")).toHaveCount(0);
  await expect(root.locator(".rv-settings-nav")).toBeHidden();
  expect(fake.stops).toHaveLength(2);
});

test("s20_28_settings_gateway_in_workshops_panel_has_no_stop_box", async ({ page, standIn }) => {
  const fake = await fakeGateway(page);
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate(() => {
    window.location.hash = "#/settings/gateway";
  });
  const { root } = opened;
  await expect(root.locator(".rv-gw-key")).toHaveText(["server.bind", "local.max_loaded_models", "hf.base_url"]);
  await expect(root.locator(".rv-gw-stop")).toBeHidden();
  await expect(root.locator(".rv-gw-danger")).toHaveCount(0);
  expect(fake.stops).toHaveLength(0);
});
