// The API screen (E-2.4, decisions 512, 519, 522, 532 and 533; the owner's
// approved sketch sketches/settings-api.html). In a browser: "API" in the
// rail between Logs and Settings, at `#/api` (until 16.48 a section of
// Settings); the heading, the version and OpenAPI pills; the tabs "Routes N"
// and "Settings reference"; every route of the Gateway's own
// `/openapi.json`, grouped by tag in the document's order, the first group
// open; "Expand all" and "Collapse all" beside the filter box on both tabs;
// the filter (every word must appear; every group open; "n of N");
// a route opened with its description, name, sign-in, marks, parameters,
// example request and answers by status; "No route matches …". The
// description is read once, with the sign-in cookie and never a key. The
// Settings reference tab: every key of the Gateway's own `/admin/schema`,
// a card per section that opens and closes like a route group (the first
// open), each key's kind, meaning, default and allowed values,
// "Takes effect: …" and its marks; the filter; "No setting matches …"
// (16.42).
// Inside Workshop's panel: only the one line, and nothing asked for
// (C-8.4: Workshop's proxy forwards only `/admin/` routes).

import type { Request } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import type { TestGateway } from "./harness/gateway.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** One operation of the document, as the test reads it. */
interface Op {
  readonly key: string;
  readonly method: string;
  readonly path: string;
  readonly tag: string;
  readonly json: Json;
}

const METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];

/** The Gateway's own description, read by the test with the key. */
async function description(gateway: TestGateway): Promise<{ doc: Json; ops: Op[] }> {
  const answer = await fetch(`${gateway.origin}/openapi.json`, { headers: { authorization: `Bearer ${gateway.apiKey}` } });
  expect(answer.status).toBe(200);
  const doc = (await answer.json()) as Json;
  const ops: Op[] = [];
  for (const [path, item] of Object.entries(doc["paths"] as Record<string, Json>)) {
    for (const [method, json] of Object.entries(item)) {
      if (METHODS.includes(method)) {
        const op = json as Json;
        const tags = op["tags"] as string[];
        ops.push({ key: `${method.toUpperCase()} ${path}`, method: method.toUpperCase(), path, tag: tags[0] ?? "", json: op });
      }
    }
  }
  return { doc, ops };
}

/** The tags, in the document's order, that some operation has. */
function groupNames(doc: Json, ops: Op[]): string[] {
  return (doc["tags"] as { name: string }[]).map((tag) => tag.name).filter((name) => ops.some((op) => op.tag === name));
}

/** The sketch's filter rule: every word in the method, path, name, group or description. */
function kept(op: Op, filter: string): boolean {
  const hay = `${op.method} ${op.path} ${String(op.json["operationId"])} ${op.tag} ${String(op.json["description"])}`.toLowerCase();
  return filter
    .toLowerCase()
    .split(/\s+/)
    .filter((word) => word !== "")
    .every((word) => hay.includes(word));
}

/** The marks the sketch shows for `op`, in its words and order. */
function markWords(op: Op): string[] {
  const words: string[] = [];
  if (op.json["x-applies"] === "staged") words.push("Waits for Apply");
  if (op.json["x-applies"] === "at_once") words.push("Changes at once");
  if (op.json["x-restart"] === true) words.push("May need a restart");
  if (op.json["x-destructive"] === true) words.push("Deletes or stops something");
  if (op.json["x-this-computer-only"] === true) words.push("This computer only");
  if (Array.isArray(op.json["security"]) && op.json["security"].length === 0) words.push("No key needed");
  return words;
}

/** The Gateway's own settings schema, read by the test with the key. */
async function settingsSchema(gateway: TestGateway): Promise<Json> {
  const answer = await fetch(`${gateway.origin}/admin/schema`, { headers: { authorization: `Bearer ${gateway.apiKey}` } });
  expect(answer.status).toBe(200);
  return (await answer.json()) as Json;
}

/** The sections the reference shows and their keys: keys outside a section first, nested tables after their parent. */
function settingSections(schema: Json): [string, string[]][] {
  const top: string[] = [];
  const out: [string, string[]][] = [];
  const table = (path: string, name: string, shape: Json): void => {
    const keys: string[] = [];
    const inner: [string, Json][] = [];
    for (const [key, value] of Object.entries(shape["properties"] as Record<string, Json>)) {
      if (value["properties"] === undefined) {
        keys.push(key);
      } else {
        inner.push([key, value]);
      }
    }
    if (keys.length > 0) {
      out.push([name, keys]);
    }
    for (const [key, value] of inner) {
      table(`${path}.${key}`, `[${path}.${key}]`, value);
    }
  };
  for (const [key, value] of Object.entries(schema["properties"] as Record<string, Json>)) {
    const items = value["items"] as Json | undefined;
    if (value["properties"] !== undefined) {
      table(key, `[${key}]`, value);
    } else if (value["type"] === "array" && items?.["properties"] !== undefined) {
      table(key, `[[${key}]]`, items);
    } else {
      top.push(key);
    }
  }
  return top.length > 0 ? [["Top of the file", top], ...out] : out;
}

/** The row of `key` in the section `section`. */
function settingRow(root: Root, section: string, key: string) {
  return root.locator(`.rv-api-section[data-section="${section}"] .rv-api-setting[data-key="${key}"]`);
}

/** Opens the API screen from the rail, between Logs and Settings (decision 533). */
async function openApi(opened: Opened): Promise<Root> {
  const { root } = opened;
  await expect(root.locator(".rv-rail-item .rv-rail-label")).toHaveText(["Local", "Remote", "Profiles", "Logs", "API", "Settings"]);
  await root.locator(".rv-rail-item", { hasText: "API" }).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/api");
  await expect(root.locator(".rv-screen-name")).toHaveText("API");
  await expect(root.locator(".rv-rail-item.rv-active .rv-rail-label")).toHaveText("API");
  return root;
}

/** The two buttons beside the filter box (decision 532). */
function fold(root: Root) {
  return { expand: root.locator(".rv-api-fold-btn", { hasText: "Expand all" }), collapse: root.locator(".rv-api-fold-btn", { hasText: "Collapse all" }) };
}

/** The page's errors, without Chrome's own line for an answer that was a 4xx or 5xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

test("e2_4_s20_7_the_api_screen_lists_every_route_grouped_by_tag_with_the_first_group_open_in_a_browser", async ({ page, gateway }) => {
  const { doc, ops } = await description(gateway);
  const asked: Request[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/openapi.json") {
      asked.push(request);
    }
  });
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);

  await expect(root.locator(".rv-api-title")).toHaveText("Runvil Gateway API");
  await expect(root.locator(".rv-api-version")).toHaveText(`version ${String((doc["info"] as Json)["version"])}`);
  await expect(root.locator(".rv-api-openapi")).toHaveText("OpenAPI 3.1");
  await expect(root.locator(".rv-api-tab")).toHaveText([`Routes ${ops.length}`, "Settings reference"]);
  await expect(root.locator(".rv-api-tab").first()).toHaveAttribute("aria-pressed", "true");
  await expect(root.locator(".rv-api-filter")).toHaveAttribute("placeholder", "Filter by address, name or words");
  await expect(root.locator(".rv-api-count")).toBeHidden();

  // Every group, in the document's tag order; only the first is open.
  const names = groupNames(doc, ops);
  await expect(root.locator(".rv-api-g-name")).toHaveText(names);
  const first = ops.filter((op) => op.tag === names[0]);
  await expect(root.locator(".rv-api-group").first().locator(".rv-api-op")).toHaveCount(first.length);
  await expect(root.locator(".rv-api-op")).toHaveCount(first.length);
  for (const [index, name] of names.entries()) {
    const size = ops.filter((op) => op.tag === name).length;
    await expect(root.locator(".rv-api-n").nth(index)).toHaveText(`${size} route${size === 1 ? "" : "s"}`);
  }
  // Each row: method, path, name and marks; /health needs no key.
  for (const op of first) {
    const row = root.locator(`.rv-api-op[data-key="${op.key}"]`);
    await expect(row.locator(".rv-api-meth")).toHaveText(op.method);
    await expect(row.locator(".rv-api-path")).toHaveText(op.path);
    await expect(row.locator(".rv-api-op-row .rv-api-name")).toHaveText(String(op.json["operationId"]));
    await expect(row.locator(".rv-api-op-row .rv-api-mk")).toHaveText(markWords(op));
  }
  await expect(root.locator('.rv-api-op[data-key="GET /health"] .rv-api-mk-open')).toHaveText("No key needed");

  // Another group opens and closes.
  const second = root.locator(".rv-api-g-head").nth(1);
  await second.click();
  await expect(root.locator(".rv-api-group").nth(1).locator(".rv-api-op")).toHaveCount(ops.filter((op) => op.tag === names[1]).length);
  await second.click();
  await expect(root.locator(".rv-api-group").nth(1).locator(".rv-api-op")).toHaveCount(0);

  // "Expand all" and "Collapse all" beside the filter box (decision 532).
  await expect(root.locator(".rv-api-tools > *")).toHaveClass(["rv-api-tabs", "rv-api-search", "rv-api-fold", "rv-api-count"]);
  const { expand, collapse } = fold(root);
  await expect(root.locator(".rv-api-fold-btn")).toHaveText(["Expand all", "Collapse all"]);
  await expect(expand).toBeEnabled();
  await expect(collapse).toBeEnabled();
  await expand.click();
  await expect(root.locator(".rv-api-op")).toHaveCount(ops.length);
  await expect(expand).toBeDisabled();
  await collapse.click();
  await expect(root.locator(".rv-api-op")).toHaveCount(0);
  await expect(root.locator(".rv-api-g-name")).toHaveText(names);
  await expect(collapse).toBeDisabled();
  await expect(expand).toBeEnabled();
  // While filtering every group is open, so both rest.
  await root.locator(".rv-api-filter").fill("download");
  await expect(expand).toBeDisabled();
  await expect(collapse).toBeDisabled();
  await root.locator(".rv-api-filter").fill("");
  await expect(root.locator(".rv-api-op")).toHaveCount(0);

  // Read once, with the cookie and never a key (S-20.2).
  expect(asked).toHaveLength(1);
  const headers = await asked[0]?.allHeaders();
  expect(headers?.["authorization"]).toBeUndefined();
  expect(headers?.["x-api-key"]).toBeUndefined();
  expect(headers?.["cookie"]).toContain("runvil-gateway-session=");
  expect((await asked[0]?.response())?.status()).toBe(200);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_the_filter_keeps_routes_with_every_word_opens_their_groups_and_says_when_nothing_matches_in_a_browser", async ({
  page,
  gateway,
}) => {
  const { doc, ops } = await description(gateway);
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  const filter = root.locator(".rv-api-filter");

  await filter.fill("download");
  const shown = ops.filter((op) => kept(op, "download"));
  expect(shown.length).toBeGreaterThan(1);
  await expect(root.locator(".rv-api-count")).toHaveText(`${shown.length} of ${ops.length}`);
  // Every group left is open, so every kept route shows.
  await expect(root.locator(".rv-api-op")).toHaveCount(shown.length);
  await expect(root.locator(".rv-api-g-name")).toHaveText(groupNames(doc, shown));
  for (const op of shown) {
    await expect(root.locator(`.rv-api-op[data-key="${op.key}"]`)).toBeVisible();
  }
  // The box keeps what was typed (it is never drawn again).
  await filter.press("End");
  await filter.pressSequentially(" post");
  const both = ops.filter((op) => kept(op, "download post"));
  await expect(root.locator(".rv-api-count")).toHaveText(`${both.length} of ${ops.length}`);
  await expect(filter).toHaveValue("download post");
  await expect(filter).toBeFocused();

  await filter.fill("teleport");
  await expect(root.locator(".rv-api-empty")).toHaveText('No route matches "teleport".');
  await expect(root.locator(".rv-api-count")).toHaveText(`0 of ${ops.length}`);
  await expect(root.locator(".rv-api-op")).toHaveCount(0);

  // Cleared: the groups as at the start.
  await filter.fill("");
  await expect(root.locator(".rv-api-count")).toBeHidden();
  await expect(root.locator(".rv-api-g-name")).toHaveText(groupNames(doc, ops));

  // The Settings reference tab starts with an empty filter.
  await filter.fill("download");
  await root.locator(".rv-api-tab", { hasText: "Settings reference" }).click();
  await expect(filter).toHaveValue("");
  await expect(filter).toHaveAttribute("placeholder", "Filter by section, setting or words");
  await expect(root.locator(".rv-api-op")).toHaveCount(0);
  await root.locator(".rv-api-tab").first().click();
  await expect(root.locator(".rv-api-g-name")).toHaveText(groupNames(doc, ops));
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_e2_2_an_opened_route_shows_its_description_sign_in_marks_parameters_example_and_answers_in_a_browser", async ({
  page,
  gateway,
}) => {
  const { ops } = await description(gateway);
  const stage = ops.find((op) => op.key === "PUT /admin/config");
  expect(stage).toBeDefined();
  if (stage === undefined) {
    return;
  }
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  await root.locator(".rv-api-filter").fill("stage_config");
  const box = root.locator('.rv-api-op[data-key="PUT /admin/config"]');
  await box.locator(".rv-api-op-row").click();
  await expect(box).toHaveClass(/rv-open/);
  const detail = box.locator(".rv-api-detail");
  await expect(detail.locator(".rv-api-desc")).toHaveText(String(stage.json["description"]));
  await expect(detail.locator(".rv-api-kv-name")).toHaveText("stage_config");
  await expect(detail.locator(".rv-api-signin")).toHaveText(
    "The Gateway's key (Authorization: Bearer or x-api-key), or the Settings page's sign-in",
  );
  await expect(detail.locator(".rv-api-signin code")).toHaveText(["Authorization: Bearer", "x-api-key"]);
  await expect(detail.locator(".rv-api-kv .rv-api-mk")).toHaveText(markWords(stage));
  // The code name is on hover.
  await expect(detail.locator(".rv-api-kv .rv-api-mk-staged")).toHaveAttribute("title", /^x-applies: staged\./);

  // The parameters, with "required" where so.
  const params = stage.json["parameters"] as { name: string; required: boolean }[];
  await expect(detail.locator(".rv-api-param-name")).toHaveText(params.map((param) => (param.required ? `${param.name}required` : param.name)));
  // The example request body, as JSON.
  const body = (((stage.json["requestBody"] as Json)["content"] as Json)["application/json"] as Json)["example"];
  await expect(detail.locator(".rv-api-json").first()).toHaveText(JSON.stringify(body, null, 2));

  // The answers by status, the first shown; "default" is the refusal.
  const responses = stage.json["responses"] as Record<string, Json>;
  const labels = Object.keys(responses).map((status) => (status === "default" ? "refusal or failure" : status));
  const buttons = detail.locator(".rv-api-st");
  await expect(buttons).toHaveText(labels);
  await expect(buttons.first()).toHaveAttribute("aria-pressed", "true");
  const okExample = ((responses["200"]?.["content"] as Json)["application/json"] as Json)["example"];
  await expect(detail.locator(".rv-api-json").last()).toHaveText(JSON.stringify(okExample, null, 2));
  await expect(detail.locator(".rv-api-st-desc")).toHaveText(String(responses["200"]?.["description"]));
  await detail.locator(".rv-api-st", { hasText: "refusal or failure" }).click();
  await expect(detail.locator('.rv-api-st[data-status="default"]')).toHaveAttribute("aria-pressed", "true");
  await expect(detail.locator(".rv-api-st-desc")).toHaveText(String(responses["default"]?.["description"]));
  await expect(detail.locator(".rv-api-json").last()).toContainText('"error"');
  await detail.locator('.rv-api-st[data-status="200"]').click();
  await expect(detail.locator(".rv-api-json").last()).toHaveText(JSON.stringify(okExample, null, 2));

  // Clicked again, the route closes.
  await box.locator(".rv-api-op-row").click();
  await expect(box.locator(".rv-api-detail")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_inside_workshops_panel_the_api_screen_shows_only_the_line_and_asks_for_nothing", async ({ page, standIn }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (path.endsWith("/openapi.json") || path.endsWith("/admin/schema") || path.endsWith("/docs")) {
      asked.push(path);
    }
  });
  const opened = await inPanel(page, standIn);
  const root = await openApi(opened);
  await expect(root.locator(".rv-api-panel-only")).toHaveText("The API reference opens in a browser: open Settings from the tray.");
  await expect(root.locator(".rv-api-title")).toHaveCount(0);
  await expect(root.locator(".rv-api-filter")).toHaveCount(0);
  await expect(root.locator(".rv-api-group")).toHaveCount(0);
  // Long enough for a call to have gone out, had one been made.
  await page.waitForTimeout(500);
  expect(asked).toEqual([]);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_e2_3_the_settings_reference_shows_every_setting_with_its_kind_default_effect_and_marks_in_a_browser", async ({ page, gateway }) => {
  const schema = await settingsSchema(gateway);
  const sections = settingSections(schema);
  const total = sections.reduce((sum, [, keys]) => sum + keys.length, 0);
  const asked: Request[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/admin/schema") {
      asked.push(request);
    }
  });
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  await root.locator(".rv-api-tab", { hasText: "Settings reference" }).click();
  await expect(root.locator(".rv-api-tab").nth(1)).toHaveAttribute("aria-pressed", "true");
  await expect(root.locator(".rv-api-filter")).toHaveAttribute("placeholder", "Filter by section, setting or words");
  await expect(root.locator(".rv-api-count")).toBeHidden();

  // A card per section, in the schema's order; only the first open, like the
  // route groups (decision 532); "Expand all" opens every one, each with
  // every key.
  await expect(root.locator(".rv-api-sec-name")).toHaveText(sections.map(([name]) => name));
  await expect(root.locator(".rv-api-section").first().locator(".rv-api-g-head")).toHaveAttribute("aria-expanded", "true");
  await expect(root.locator(".rv-api-setting")).toHaveCount(sections[0]?.[1].length ?? 0);
  const { expand, collapse } = fold(root);
  await expand.click();
  await expect(root.locator(".rv-api-setting")).toHaveCount(total);
  await expect(expand).toBeDisabled();
  for (const [index, [, keys]] of sections.entries()) {
    const card = root.locator(".rv-api-section").nth(index);
    await expect(card.locator(".rv-api-n")).toHaveText(`${keys.length} setting${keys.length === 1 ? "" : "s"}`);
    expect(await card.locator(".rv-api-setting").evaluateAll((rows) => rows.map((row) => (row as HTMLElement).dataset["key"]))).toEqual(keys);
  }

  // A row: key and kind; meaning with default and allowed values; when it takes effect; marks.
  const server = ((schema["properties"] as Record<string, Json>)["server"] as Json)["properties"] as Record<string, Json>;
  const bind = settingRow(root, "[server]", "bind");
  await expect(bind.locator(".rv-api-set-kind")).toHaveText("text");
  await expect(bind.locator(".rv-api-set-desc")).toContainText(String(server["bind"]?.["description"]));
  await expect(bind.locator(".rv-api-set-line")).toHaveText(`Default: ${String(server["bind"]?.["default"])} · Allowed: any text`);
  await expect(bind.locator(".rv-api-set-applies .rv-api-mk")).toHaveText("Takes effect: Next start");
  await expect(bind.locator(".rv-api-set-applies .rv-api-mk")).toHaveAttribute("title", /^x-applies: next_start\./);
  await expect(bind.locator(".rv-api-set-marks .rv-api-mk")).toHaveText(["Edit gateway.toml by hand"]);
  await expect(bind.locator(".rv-api-set-marks .rv-api-mk")).toHaveAttribute("title", /^x-changeable: false\./);
  const port = settingRow(root, "[server]", "lan_port");
  await expect(port.locator(".rv-api-set-kind")).toHaveText("whole number");
  await expect(port.locator(".rv-api-set-line")).toHaveText(`Default: ${String(server["lan_port"]?.["default"])} · Allowed: 1 to 65535`);
  await expect(settingRow(root, "[server]", "log_level").locator(".rv-api-set-kind")).toHaveText("choice");
  await expect(settingRow(root, "[server]", "request_monitor").locator(".rv-api-set-applies .rv-api-mk")).toHaveText("Takes effect: Next request");
  // A secret: "none" as its default and its mark; the key itself is never on the page.
  const secret = settingRow(root, "[server]", "api_key");
  await expect(secret.locator(".rv-api-set-line")).toHaveText(/^Default: none · /);
  await expect(secret.locator(".rv-api-set-marks .rv-api-mk")).toHaveText(["Edit gateway.toml by hand", "Secret: never shown"]);
  await expect(secret.locator(".rv-api-mk-danger")).toHaveAttribute("title", /^writeOnly: true\./);
  expect(await root.locator(".rv-api").innerText()).not.toContain(gateway.apiKey);
  // Kept with no effect: its mark, and no "Takes effect".
  const kept = settingRow(root, "[local]", "llama_backend");
  await expect(kept.locator(".rv-api-set-marks .rv-api-mk")).toHaveText(["Kept, no effect"]);
  await expect(kept.locator(".rv-api-set-applies .rv-api-mk")).toHaveCount(0);
  // An entry's required key, and a table inside an entry as a section of its own.
  await expect(settingRow(root, "[[local_model]]", "name").locator(".rv-api-set-line")).toHaveText(/^Required · /);
  await expect(root.locator('.rv-api-section[data-section="[local_model.speculative]"]')).toBeVisible();

  // "Collapse all" closes every card; a card's head opens it again.
  await collapse.click();
  await expect(root.locator(".rv-api-setting")).toHaveCount(0);
  await expect(collapse).toBeDisabled();
  const serverCard = root.locator('.rv-api-section[data-section="[server]"]');
  await serverCard.locator(".rv-api-g-head").click();
  await expect(serverCard.locator(".rv-api-g-head")).toHaveAttribute("aria-expanded", "true");
  await expect(serverCard.locator(".rv-api-arrow")).toHaveText("▾");
  await expect(root.locator(".rv-api-setting")).toHaveCount(sections.find(([name]) => name === "[server]")?.[1].length ?? 0);

  // Read once, with the cookie and never a key (S-20.2).
  expect(asked).toHaveLength(1);
  const headers = await asked[0]?.allHeaders();
  expect(headers?.["authorization"]).toBeUndefined();
  expect(headers?.["x-api-key"]).toBeUndefined();
  expect(headers?.["cookie"]).toContain("runvil-gateway-session=");
  expect((await asked[0]?.response())?.status()).toBe(200);
  await expect(root.locator(".rv-notice")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});

test("e2_4_the_settings_filter_keeps_rows_with_every_word_and_says_when_nothing_matches_in_a_browser", async ({ page, gateway }) => {
  const sections = settingSections(await settingsSchema(gateway));
  const opened = await inBrowser(page, gateway);
  const root = await openApi(opened);
  await root.locator(".rv-api-tab", { hasText: "Settings reference" }).click();
  const filter = root.locator(".rv-api-filter");

  // By section.
  await filter.fill("web_search");
  await expect(root.locator(".rv-api-sec-name")).toHaveText(["[tools.web_search]"]);
  const search = sections.find(([name]) => name === "[tools.web_search]")?.[1] ?? [];
  await expect(root.locator(".rv-api-setting")).toHaveCount(search.length);
  // By section and key: every word must appear; no count on this tab (the sketch).
  await filter.fill("server max_request");
  await expect(root.locator(".rv-api-sec-name")).toHaveText(["[server]"]);
  await expect(root.locator(".rv-api-setting")).toHaveCount(1);
  await expect(settingRow(root, "[server]", "max_request_mb")).toBeVisible();
  await expect(root.locator(".rv-api-count")).toBeHidden();
  // The box keeps what was typed; nothing matches.
  await filter.press("End");
  await filter.pressSequentially(" teleport");
  await expect(filter).toHaveValue("server max_request teleport");
  await expect(filter).toBeFocused();
  await expect(root.locator(".rv-api-empty")).toHaveText('No setting matches "server max_request teleport".');
  await expect(root.locator(".rv-api-setting")).toHaveCount(0);

  // Cleared: every section again.
  await filter.fill("");
  await expect(root.locator(".rv-api-sec-name")).toHaveText(sections.map(([name]) => name));
  // Back on Routes the filter starts empty and the settings go.
  await filter.fill("token");
  await root.locator(".rv-api-tab").first().click();
  await expect(filter).toHaveValue("");
  await expect(root.locator(".rv-api-setting")).toHaveCount(0);
  expect(pageErrors(opened)).toEqual([]);
});
