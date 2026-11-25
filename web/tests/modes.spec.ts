// The two ways of opening the page (S-20.2, S-20.4, C-8.2): in a browser
// every call is a request to the page's own address with the sign-in
// cookie and never a key; in Workshop's panel every call goes through the
// bridge and the page makes no request of its own; a panel without a good
// bridge stays inert.

import type { Request } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { loopbackOrigin } from "../src/core/mode.ts";
import { inBrowser, inPanel } from "./harness/open.ts";

test("s20_2_in_a_browser_calls_go_to_the_pages_own_address_with_the_cookie_and_no_key", async ({ page, gateway }) => {
  const calls: Request[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname.startsWith("/admin/")) {
      calls.push(request);
    }
  });
  const opened = await inBrowser(page, gateway);
  await expect(opened.root.locator(".rv-pill-value").nth(1)).not.toHaveText("…");
  expect(calls.length).toBeGreaterThan(0);
  // The pills' route, the Local screen's list (the test Gateway has no
  // model, so no model's details are asked), in a browser only the title
  // bar's downloads bar (S-20.8, milestone 6.3), and the changes bar's
  // dirty check (S-20.21; nothing is staged, so no review is read).
  const routes = ["system", "library", "downloads", "config-dirty"].map((route) => `${gateway.origin}/admin/${route}`);
  for (const call of calls) {
    expect(routes).toContain(call.url());
    const headers = await call.allHeaders();
    expect(headers["authorization"]).toBeUndefined();
    expect(headers["x-api-key"]).toBeUndefined();
    expect(headers["cookie"]).toContain("runvil-gateway-session=");
    // The Gateway takes the cookie only from the page itself (S-3.3).
    expect((await call.response())?.status()).toBe(200);
  }
  expect(await page.evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);
});

test("c8_2_s20_4_in_workshops_panel_calls_go_through_the_bridge_and_the_page_requests_only_its_files", async ({
  page,
  standIn,
}) => {
  const fromPage: string[] = [];
  const bridged: string[] = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (request.frame().url().includes("/gateway/config/") || url.pathname.startsWith("/gateway/config/")) {
      fromPage.push(url.pathname);
    } else if (url.pathname.startsWith("/gateway/api/")) {
      bridged.push(`${request.method()} ${url.pathname}${url.search}`);
    }
  });
  const sent: unknown[] = [];
  await page.exposeFunction("rvRecord", (message: unknown) => sent.push(message));
  await page.addInitScript(() => {
    window.addEventListener("message", (event) => {
      const record = Reflect.get(window, "rvRecord") as ((message: unknown) => void) | undefined;
      if (window.top === window) {
        record?.({ origin: event.origin, data: event.data as unknown });
      }
    });
  });
  const opened = await inPanel(page, standIn);
  await expect(opened.root.locator(".rv-pill-value").nth(1)).not.toHaveText("…");

  // The page's own requests are only its files; its calls are messages.
  for (const path of fromPage) {
    expect(path, "the page requests only its own files").toMatch(/^\/gateway\/config\/(|app\.js|app\.css|icons\/[\w@.-]+\.png)$/);
  }
  expect(bridged.length).toBeGreaterThan(0);
  for (const call of bridged) {
    expect(["GET /gateway/api/admin/system", "GET /gateway/api/admin/library", "GET /gateway/api/admin/config-dirty"]).toContain(call);
  }
  // What the page posted to Workshop, from Workshop's own origin.
  const messages = sent as { origin: string; data: Record<string, unknown> }[];
  expect(messages.every((message) => message.origin === standIn.origin)).toBe(true);
  const types = messages.map((message) => message.data["type"]);
  expect(types[0]).toBe("rv-bridge-ready");
  const apis = messages.filter((message) => message.data["type"] === "rv-api").map((message) => message.data);
  expect(apis.length).toBeGreaterThan(0);
  for (const api of apis) {
    expect(api).toEqual({
      type: "rv-api",
      id: expect.stringMatching(/.+/),
      method: "GET",
      path: expect.stringMatching(/^\/admin\/(system|library|config-dirty)$/),
      body: null,
    });
  }
  expect(new Set(apis.map((api) => api["id"])).size, "each call's id is its own").toBe(apis.length);
  expect(bridged.some((call) => call.includes("/admin/progress"))).toBe(false);
});

test("s20_4_c8_2_a_panel_without_a_good_bridge_stays_inert", async ({ page, gateway, standIn }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (!path.startsWith("/gateway/config/") && !path.startsWith("/config/")) {
      asked.push(request.url());
    }
  });
  const bad = [
    null,
    "",
    "https://example.com",
    `${standIn.origin}/`,
    `${standIn.origin}/path`,
    "http://192.168.1.20:5000",
    "ftp://127.0.0.1:21",
    "http://127.0.0.1.example.com",
    "http://user@127.0.0.1:5000",
  ];
  for (const bridge of bad) {
    const query = bridge === null ? "?mode=panel" : `?mode=panel&bridge=${encodeURIComponent(bridge)}`;
    for (const origin of [standIn.origin, gateway.origin]) {
      const prefix = origin === standIn.origin ? "/gateway/config/" : "/config/";
      await page.goto(`${origin}${prefix}${query}`);
      await expect(page.locator("html")).toHaveAttribute("data-ready", "true");
      await expect(page.locator(".rv-waiting")).toHaveText(
        "Waiting for Workshop: the Gateway's data isn't available here.",
      );
      await expect(page.locator(".rv-product")).toHaveText("Runvil Gateway");
      await expect(page.locator(".rv-pill-value")).toHaveText(["…", "…", "…", "…"]);
    }
  }
  await page.waitForTimeout(500);
  expect(asked, "no call and no request").toEqual([]);
});

test("s20_4_c8_2_messages_from_another_origin_or_from_a_window_other_than_the_parent_are_ignored", async ({
  page,
  standIn,
}) => {
  const opened = await inPanel(page, standIn);
  await expect(opened.root.locator(".rv-pill-value").nth(1)).not.toHaveText("…");
  // Two more frames in Workshop's page: one of another (opaque) origin,
  // one of Workshop's own origin that is not the panel's parent.
  await page.evaluate(() => {
    for (const [name, sandbox] of [
      ["other-origin", "allow-scripts"],
      ["sibling", "allow-scripts allow-same-origin"],
    ] as const) {
      const frame = document.createElement("iframe");
      frame.name = name;
      frame.setAttribute("sandbox", sandbox);
      frame.srcdoc = "<p>another frame</p>";
      document.body.append(frame);
    }
  });
  const frameNamed = async (name: string) => {
    const found = await (await page.locator(`iframe[name=${name}]`).elementHandle())?.contentFrame();
    if (found === null || found === undefined) {
      throw new Error(`no frame ${name}`);
    }
    return found;
  };
  await expect.poll(() => page.frames().length).toBe(4);
  const elsewhere = (): Promise<void> =>
    opened.frame().evaluate(() => history.replaceState(null, "", "#/elsewhere"));
  for (const sender of ["other-origin", "sibling"]) {
    await elsewhere();
    const origin = await (await frameNamed(sender)).evaluate((target) => {
      const panel = window.parent.frames[0];
      panel?.postMessage({ type: "rv-context", theme: "dark", route: "#/local" }, "*");
      panel?.postMessage({ type: "rv-api-result", id: "rv-1", status: 401, body: "", contentType: null }, "*");
      return [window.origin, target] as const;
    }, standIn.origin);
    expect(origin[0], sender).toBe(sender === "other-origin" ? "null" : standIn.origin);
    await page.waitForTimeout(300);
    expect(new URL(opened.frame().url()).hash, `${sender}'s context is ignored`).toBe("#/elsewhere");
  }
  // Workshop itself is listened to.
  await page.evaluate((target) => {
    const frame = document.getElementById("panel") as HTMLIFrameElement;
    frame.contentWindow?.postMessage({ type: "rv-context", theme: "dark", route: "#/local" }, target);
  }, standIn.origin);
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/local");
  await expect(opened.root.locator(".rv-notice")).toHaveCount(0);
});

test("s20_4_a_panel_page_opened_on_its_own_with_a_good_bridge_waits_for_workshop", async ({ page, standIn }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    if (!new URL(request.url()).pathname.startsWith("/gateway/config/")) {
      asked.push(request.url());
    }
  });
  await page.goto(`${standIn.origin}/gateway/config/?mode=panel&bridge=${encodeURIComponent(standIn.origin)}`);
  await expect(page.locator("html")).toHaveAttribute("data-ready", "true");
  await expect(page.locator(".rv-waiting")).toHaveText("Waiting for Workshop: the Gateway's data isn't available here.");
  await page.waitForTimeout(500);
  expect(asked, "no call and no request").toEqual([]);
});

test("s20_4_the_bridge_origin_is_read_as_the_browser_writes_origins", () => {
  for (const [given, origin] of [
    ["http://127.0.0.1:5000", "http://127.0.0.1:5000"],
    ["HTTP://LOCALHOST:5000", "http://localhost:5000"],
    ["http://127.0.0.1:80", "http://127.0.0.1"],
    ["https://[::1]:443", "https://[::1]"],
    ["https://127.255.0.9", "https://127.255.0.9"],
  ] as const) {
    expect(loopbackOrigin(given), given).toBe(origin);
  }
  for (const bad of [
    "http://127.0.0.1:5000/",
    "http://127.0.0.1:5000/x",
    "http://127.0.0.1:5000?x",
    "http://127.0.0.1:5000#x",
    "http://user@127.0.0.1:5000",
    "http://128.0.0.1:5000",
    "http://example.com",
    "ws://127.0.0.1:5000",
    "127.0.0.1:5000",
  ]) {
    expect(loopbackOrigin(bad), bad).toBeNull();
  }
});
