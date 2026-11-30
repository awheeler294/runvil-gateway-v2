// Settings > Security (milestone 18.10, features 27 and 35; S-3.19, S-3.21,
// S-3.16, E-1.17, S-20.25, S-20.29; decisions 615, 616 and 620; the lock of
// decision 621 lifted in 19.1; the owner's approved sketch
// sketches/settings-secrets-security.html), in a browser and in Workshop's
// panel: the allowed websites with their staged marks, a bad one refused
// with the Gateway's words and nothing sent; the public address turned on
// from a browser (staged, with the sketch's warning), never from the panel
// (S-20.25's line, nothing sent), and a running one turned off; the named
// keys' table, Revoke asking first. The last test makes a key in the real
// Gateway: shown once, gone after Done and after leaving the screen, and
// never in the browser's storage, the console, the request monitor or the
// Gateway's files (gateway.log included).

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { filesHolding } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One call the page made. */
interface Call {
  readonly method: string;
  readonly path: string;
  readonly body: string | null;
}

/** The faked routes. */
interface Fake {
  dirty: boolean;
  revision: number;
  config: Json;
  pending: Json | null;
  tunnel: Json;
  keys: Json[];
  readonly calls: Call[];
  sent(): Call[];
}

const KEYS: Json[] = [
  { id: "3fa9c1d27b6e8a04", name: "Harness on the laptop", hint: "rvgw-…4e1a", scope: "stage", created_at: "2026-11-20T09:14:00Z", expires_at: "2027-02-18T00:00:00Z", expired: false, last_used_at: "2026-11-27T21:02:00Z" },
  { id: "a07b55e1c9d3f210", name: "Home Assistant", hint: "rvgw-…b7d0", scope: "read", created_at: "2026-10-02T18:40:00Z", expires_at: "2026-11-01T00:00:00Z", expired: true, last_used_at: null },
];

async function fakeGateway(page: Page, tunnel: Json): Promise<Fake> {
  const fake: Fake = {
    dirty: false,
    revision: 1,
    config: { server: { cors_origins: ["https://app.example.com"], public_tunnel: tunnel["value"] === true } },
    pending: null,
    tunnel,
    keys: [...KEYS],
    calls: [],
    sent: () => fake.calls.filter((call) => call.method !== "GET"),
  };
  await page.route(
    (url) => /\/admin\/(config|config-dirty|config-pending|api-keys(\/[^/]+)?)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const method = request.method();
      fake.calls.push({ method, path, body: request.postData() });
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      const revision = `r${fake.revision}`;
      const server = fake.config["server"] as Json;
      if (method === "GET" && path === "/admin/config") {
        await json(200, {
          revision,
          config: fake.config,
          settings: { "server.cors_origins": { value: server["cors_origins"] }, "server.public_tunnel": fake.tunnel },
        });
      } else if (method === "GET" && path === "/admin/config-dirty") {
        await json(200, { dirty: fake.dirty, files: [], sections: [], revision });
      } else if (method === "GET" && path === "/admin/config-pending") {
        await json(200, { pending: fake.dirty, config: fake.pending, changes: [], restart_required: false, file_changed_since_staged: false, revision });
      } else if (method === "PUT" && path === "/admin/config") {
        fake.pending = (JSON.parse(request.postData() ?? "{}") as Json)["config"] as Json;
        fake.dirty = true;
        fake.revision += 1;
        await json(200, { staged: ["gateway.toml.next"], revision: `r${fake.revision}` });
      } else if (method === "GET" && path === "/admin/api-keys") {
        await json(200, { keys: fake.keys });
      } else if (method === "DELETE" && path.startsWith("/admin/api-keys/")) {
        const id = decodeURIComponent(path.slice("/admin/api-keys/".length));
        fake.keys = fake.keys.filter((key) => key["id"] !== id);
        await json(200, { revoked: id });
      } else {
        await json(404, { error: { message: "not faked", type: "invalid_request_error", code: "not_found" } });
      }
    },
  );
  return fake;
}

type Open = (hash: string) => Promise<Opened>;

const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => async (hash) => {
  const opened = await inPanel(page, standIn);
  await opened.frame().evaluate((wanted) => {
    window.location.hash = wanted;
  }, hash);
  return opened;
};

const origin = (root: Root, text: string) => root.locator(".rv-secu-origin").filter({ has: root.locator(".rv-secu-o", { hasText: new RegExp(`^${text.replace(/[.]/g, "\\.")}$`) }) });
const tunnelCard = (root: Root) => root.locator('.rv-secu-card[data-card="tunnel"]');
const keyRow = (root: Root, name: string) => root.locator(".rv-secu-keyrow").filter({ has: root.locator(".rv-secu-kname", { hasText: name }) });

async function securityScreen(page: Page, open: Open, panel: boolean): Promise<void> {
  const fake = await fakeGateway(page, { value: false, state: "off" });
  const opened = await open("#/settings/security");
  const { root } = opened;

  await expect(root.locator(".rv-set-item.rv-active")).toHaveText("Security");
  await expect(root.locator(".rv-secu-ctitle")).toHaveText(["Allowed websites", "Public address", "Named keys"]);

  // Allowed websites: the list in effect; a bad one refused with the Gateway's words, nothing sent.
  await expect(root.locator(".rv-secu-o")).toHaveText(["https://app.example.com"]);
  await root.locator(".rv-secu-origin-in").fill("example.com/app");
  await root.locator(".rv-secu-addline button", { hasText: "Add" }).click();
  await expect(root.locator('.rv-secu-err[role="alert"]')).toHaveText(
    'server.cors_origins: "example.com/app" is not a website origin (scheme://host[:port], no path; "*" is not allowed)',
  );
  expect(fake.sent()).toEqual([]);
  // A good one is staged into the bar, marked until Apply.
  await root.locator(".rv-secu-origin-in").fill("  http://localhost:5173 ");
  await root.locator(".rv-secu-origin-in").press("Enter");
  await expect(origin(root, "http://localhost:5173").locator(".rv-secu-chip")).toHaveText("Added, waiting for Apply");
  await expect(root.locator(".rv-secu-origin-in")).toHaveValue("");
  const put = fake.sent().filter((call) => call.method === "PUT");
  expect(put).toHaveLength(1);
  expect(((JSON.parse(put[0]?.body ?? "{}") as Json)["config"] as Json)["server"]).toEqual({ cors_origins: ["https://app.example.com", "http://localhost:5173"], public_tunnel: false });
  await expect(root.locator(".rv-cbar")).toBeVisible();
  // Removing one in effect is staged and marked too.
  await origin(root, "https://app.example.com").locator("button", { hasText: "Remove" }).click();
  await expect(origin(root, "https://app.example.com").locator(".rv-secu-chip")).toHaveText("Removed, waiting for Apply");

  // The public address: off, with no warning.
  const card = tunnelCard(root);
  const toggle = card.locator(".rv-secu-switch");
  await expect(card.locator(".rv-secu-state")).toHaveText("Off");
  await expect(card.locator(".rv-secu-warn")).toHaveCount(0);
  const puts = fake.sent().filter((call) => call.method === "PUT").length;
  if (panel) {
    // In Workshop's panel it is never turned on: S-20.25's line, nothing sent.
    await expect(toggle).toBeDisabled();
    await expect(toggle).toHaveAttribute("title", "Turn this on from Settings opened from the tray.");
    await expect(card.locator(".rv-secu-panel")).toHaveText("Turn this on from Settings opened from the tray.");
    expect(fake.sent().filter((call) => call.method === "PUT")).toHaveLength(puts);
  } else {
    // In a browser the switch turns it on, staged, with the sketch's warning.
    await expect(card.locator(".rv-secu-panel")).toHaveCount(0);
    await expect(toggle).toBeEnabled();
    await toggle.click();
    await expect(card.locator(".rv-secu-waiting")).toHaveText("Waiting for Apply: turn on.");
    await expect(toggle).toHaveAttribute("aria-checked", "true");
    await expect(card.locator(".rv-secu-warn")).toContainText("Anyone who has this address and one of your keys can use your models");
    const sent = fake.sent().filter((call) => call.method === "PUT");
    expect(sent).toHaveLength(puts + 1);
    expect((((JSON.parse(sent.at(-1)?.body ?? "{}") as Json)["config"] as Json)["server"] as Json)["public_tunnel"]).toBe(true);
  }

  // Named keys: name, hint, the scope's words with its code name, created, expires with Expired, last used.
  await expect(root.locator(".rv-secu-kname")).toHaveText(["Harness on the laptop", "Home Assistant"]);
  await expect(keyRow(root, "Harness on the laptop").locator(".rv-secu-scope")).toHaveText("Stage changes");
  await expect(keyRow(root, "Harness on the laptop").locator(".rv-secu-scope")).toHaveAttribute("title", "stage");
  await expect(keyRow(root, "Home Assistant").locator(".rv-secu-scope")).toHaveText("Read only");
  await expect(keyRow(root, "Home Assistant").locator(".rv-secu-expired")).toHaveText("Expired");
  await expect(keyRow(root, "Home Assistant").locator("td").nth(5)).toHaveText("Never");
  await expect(keyRow(root, "Harness on the laptop").locator("td").nth(1)).toHaveText("rvgw-…4e1a");

  // Revoke asks first, in red; Cancel sends nothing.
  await keyRow(root, "Home Assistant").locator("button", { hasText: "Revoke" }).click();
  await expect(root.locator(".rv-secu-confirm")).toContainText('Revoke "Home Assistant"? Any program using it stops working at once.');
  expect(fake.sent().filter((call) => call.method === "DELETE")).toEqual([]);
  await root.locator(".rv-secu-confirm button", { hasText: "Cancel" }).click();
  await expect(root.locator(".rv-secu-confirm")).toHaveCount(0);
  expect(fake.sent().filter((call) => call.method === "DELETE")).toEqual([]);
  await keyRow(root, "Home Assistant").locator("button", { hasText: "Revoke" }).click();
  await root.locator(".rv-secu-dorevoke").click();
  await expect(root.locator(".rv-secu-kname")).toHaveText(["Harness on the laptop"]);
  expect(fake.sent().filter((call) => call.method === "DELETE").map((call) => call.path)).toEqual(["/admin/api-keys/a07b55e1c9d3f210"]);

  // A key with no name is refused here, nothing sent.
  await root.locator(".rv-secu-newkey").click();
  await expect(root.locator(".rv-secu-exp-in")).toHaveValue("In 90 days");
  await root.locator(".rv-secu-form button", { hasText: "Create key" }).click();
  await expect(root.locator(".rv-secu-form .rv-secu-err")).toHaveText("Give the key a name (1 to 64 characters).");
  expect(fake.sent().filter((call) => call.method === "POST")).toEqual([]);
  expect(opened.errors.filter((error) => !error.includes("Failed to load resource"))).toEqual([]);
}

test("s3_19_s3_21_s3_16_settings_security_in_a_browser", async ({ page, gateway }) => {
  await securityScreen(page, (hash) => inBrowser(page, gateway, hash), false);
});

test("s20_25_s3_16_settings_security_in_workshops_panel", async ({ page, standIn }) => {
  await securityScreen(page, panelOpen(page, standIn), true);
});

test("s3_21_a_running_public_address_shows_its_address_and_can_be_turned_off", async ({ page, gateway }) => {
  const address = "https://calm-river.trycloudflare.com";
  const fake = await fakeGateway(page, { value: true, state: "running", address });
  const { root } = await inBrowser(page, gateway, "#/settings/security");
  const card = tunnelCard(root);
  await expect(card.locator(".rv-secu-state")).toHaveText("Running");
  await expect(card.locator(".rv-secu-addr span")).toHaveText(address);
  await expect(card.locator(".rv-secu-errbox")).toHaveCount(0);
  await expect(card.locator(".rv-secu-warn")).toContainText("Anyone who has this address and one of your keys can use your models");
  const toggle = card.locator(".rv-secu-switch");
  await expect(toggle).toBeEnabled();
  await expect(toggle).toHaveAttribute("aria-checked", "true");
  await toggle.click();
  await expect(card.locator(".rv-secu-waiting")).toHaveText("Waiting for Apply: turn off.");
  const put = fake.sent().filter((call) => call.method === "PUT");
  expect(((JSON.parse(put[0]?.body ?? "{}") as Json)["config"] as Json)["server"]).toEqual({ cors_origins: ["https://app.example.com"], public_tunnel: false });
  // Off as staged: in a browser it can be turned on again.
  await expect(toggle).toBeEnabled();
});

/** Every place in the page a key could show: the text, every attribute and every form value. */
function everyText(): string[] {
  const found = [document.body.innerText, document.cookie];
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

test("s3_16_s20_29_a_new_key_is_shown_once_and_kept_nowhere", async ({ page, gateway }) => {
  const logged: string[] = [];
  page.on("console", (message) => logged.push(message.text()));
  const opened = await inBrowser(page, gateway, "#/settings/security");
  const { root } = opened;
  const make = async (name: string): Promise<string> => {
    await root.locator(".rv-secu-newkey").click();
    await root.locator(".rv-secu-name-in").fill(name);
    await root.locator(".rv-secu-scope-in").selectOption("read");
    await root.locator(".rv-secu-exp-in").selectOption("In 30 days");
    await root.locator(".rv-secu-form button", { hasText: "Create key" }).click();
    await expect(root.locator(".rv-secu-once")).toContainText(`Your new key for "${name}"`);
    await expect(root.locator(".rv-secu-oncenote")).toHaveText("Copy it now and give it to the program. You won't see it again.");
    return (await root.locator(".rv-secu-key").textContent()) ?? "";
  };
  const first = await make("Harness on the desktop");
  expect(first.length).toBeGreaterThan(20);
  await expect(keyRow(root, "Harness on the desktop").locator(".rv-secu-scope")).toHaveText("Read only");
  // Done forgets it.
  await root.locator(".rv-secu-once button", { hasText: "Done" }).click();
  await expect(root.locator(".rv-secu-once")).toHaveCount(0);
  // Leaving the screen forgets it too.
  const second = await make("Second program");
  await opened.frame().evaluate(() => {
    window.location.hash = "#/settings/api-keys";
  });
  await expect(root.locator(".rv-set-item.rv-active")).toHaveText("API Keys");
  await opened.frame().evaluate(() => {
    window.location.hash = "#/settings/security";
  });
  await expect(root.locator(".rv-secu-kname")).toHaveText(["Harness on the desktop", "Second program"]);
  await expect(root.locator(".rv-secu-once")).toHaveCount(0);

  for (const key of [first, second]) {
    const shown = await opened.frame().evaluate(everyText);
    expect(shown.filter((text) => text.includes(key)), "never in the page after").toEqual([]);
    expect(logged.filter((text) => text.includes(key)), "never in the console").toEqual([]);
    const scanned = filesHolding(gateway.root, key);
    expect(scanned.holding, "never in the Gateway's files in plain text, gateway.log included").toEqual([]);
    const monitor = await fetch(`${gateway.origin}/admin/requests`, { headers: { authorization: `Bearer ${gateway.apiKey}` } });
    expect(await monitor.text(), "never in the request monitor").not.toContain(key);
  }
  const kept = await opened.frame().evaluate(async () => [localStorage.length, sessionStorage.length, (await indexedDB.databases()).length]);
  expect(kept, "nothing kept in the browser's storage").toEqual([0, 0, 0]);
  expect(opened.errors).toEqual([]);
});
