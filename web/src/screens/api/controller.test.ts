// The API screen's controller (controller.ts, E-2.4, C-8.4, decisions 512,
// 519, 532 and 533): inside Workshop's panel only the one line and no call
// at all; in a browser the description read once, the first group open,
// every group open while filtering with "n of N", a route opened with its
// first answer, the answers switched, and "No route matches …"; the settings
// schema read once with it, the Settings reference tab and its filter, "No
// setting matches …" (16.42); its section cards open and close like the
// route groups, the first open, and "Expand all" and "Collapse all" on both
// tabs (16.48). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type ApiDeps, type ApiView, DOCS_PATH, PANEL_LINE, type Place, openApi } from "./controller.ts";

const KEY = [{ bearer: [] }, { api_key: [] }, { cookie: [] }];

function op(id: string, tag: string, statuses: string[]): Record<string, unknown> {
  return {
    operationId: id,
    description: `${id} does something.`,
    tags: [tag],
    "x-applies": "none",
    security: KEY,
    responses: Object.fromEntries(statuses.map((status) => [status, { description: `${status} answer.` }])),
  };
}

const DOCUMENT = {
  openapi: "3.1.0",
  info: { version: "0.4.0-dev" },
  tags: [{ name: "Settings" }, { name: "Downloads" }],
  paths: {
    "/admin/config": { get: op("get_config", "Settings", ["200", "default"]) },
    "/admin/downloads": { get: op("list_downloads", "Downloads", ["200"]), post: op("start_download", "Downloads", ["202", "default"]) },
  },
};

const SCHEMA = {
  type: "object",
  properties: {
    server: {
      type: "object",
      properties: {
        bind: { type: "string", description: "The address the Gateway listens on.", "x-applies": "next_start", "x-changeable": false },
        request_monitor: { type: "boolean", description: "Keep recent requests.", default: true, "x-applies": "next_request" },
      },
    },
    hf: { type: "object", properties: { token: { type: "string", description: "The Hugging Face token.", writeOnly: true, "x-applies": "next_request" } } },
  },
};

/** The section opened in `mode` against a fake description and schema; its views and calls. */
function opened(mode: "browser" | "panel", answer: unknown = DOCUMENT, schema: unknown = SCHEMA, place: Place = "screen") {
  const views: ApiView[] = [];
  let calls = 0;
  let schemaCalls = 0;
  let release: (value: unknown) => void = () => undefined;
  const deps: ApiDeps = {
    describe() {
      calls += 1;
      return new Promise((resolve) => {
        release = resolve;
      });
    },
    schema() {
      schemaCalls += 1;
      return Promise.resolve(schema);
    },
    // Try it is tested in try-controller.test.ts.
    tryIt: { send: () => Promise.resolve(undefined), copy: () => undefined, signedIn: () => true, revision: () => Promise.resolve(undefined), changed: () => undefined },
  };
  const section = openApi(mode, deps, (view) => views.push(view), place);
  return {
    section,
    views,
    calls: () => calls,
    schemaCalls: () => schemaCalls,
    answer: async () => {
      release(answer);
      await new Promise((resolve) => setTimeout(resolve, 0));
    },
    last(): Extract<ApiView, { kind: "shown" }> {
      const view = views.at(-1);
      assert.equal(view?.kind, "shown");
      return view as Extract<ApiView, { kind: "shown" }>;
    },
  };
}

test("e2_4_panel_shows_only_the_line", async () => {
  const panel = opened("panel");
  await panel.answer();
  assert.deepEqual(panel.views, [{ kind: "panel", line: PANEL_LINE }]);
  assert.equal(PANEL_LINE, "The API reference opens in a browser: open Settings from the tray.");
  // Not even /admin/schema, which Workshop's proxy would pass (decision 519).
  assert.equal(panel.calls(), 0);
  assert.equal(panel.schemaCalls(), 0);
  panel.section.press({ does: "filter", text: "download" });
  assert.equal(panel.views.length, 1);
});

test("e2_4_open_in_a_new_tab_leads_to_docs_only_from_the_api_screen_in_a_browser", async () => {
  // The API screen in a browser: the button opens /docs (decisions 512 and 533).
  const settings = opened("browser");
  await settings.answer();
  assert.equal(DOCS_PATH, "/docs");
  assert.equal(settings.last().newTab, "/docs");
  settings.section.press({ does: "tab", tab: "settings" });
  assert.equal(settings.last().newTab, "/docs");
  // On /docs itself it is not shown; the rest is the same view.
  const docs = opened("browser", DOCUMENT, SCHEMA, "docs");
  await docs.answer();
  assert.equal(docs.last().newTab, null);
  assert.deepEqual(
    docs.last().groups.map((group) => [group.name, group.open]),
    [
      ["Settings", true],
      ["Downloads", false],
    ],
  );
  assert.equal(docs.calls(), 1);
  assert.equal(docs.schemaCalls(), 1);
  // Inside the panel: only the line, so no button.
  const panel = opened("panel");
  await panel.answer();
  assert.deepEqual(panel.views, [{ kind: "panel", line: PANEL_LINE }]);
});

test("e2_4_the_description_is_read_once_with_the_first_group_open", async () => {
  const tab = opened("browser");
  assert.deepEqual(tab.views, [{ kind: "waiting" }]);
  await tab.answer();
  assert.equal(tab.calls(), 1);
  const view = tab.last();
  assert.equal(view.doc.version, "0.4.0-dev");
  assert.equal(view.tab, "routes");
  assert.equal(view.count, null);
  assert.equal(view.empty, null);
  assert.deepEqual(
    view.groups.map((group) => [group.name, group.open, group.size, group.routes.length]),
    [
      ["Settings", true, "1 route", 1],
      ["Downloads", false, "2 routes", 2],
    ],
  );
  tab.section.press({ does: "group", name: "Downloads" });
  tab.section.press({ does: "group", name: "Settings" });
  assert.deepEqual(
    tab.last().groups.map((group) => group.open),
    [false, true],
  );
  // Nothing it can read: the reason was shown by the page's calls.
  const failed = opened("browser", null);
  await failed.answer();
  assert.deepEqual(failed.views.at(-1), { kind: "failed" });
});

test("e2_4_filtering_opens_every_group_counts_and_says_when_nothing_matches", async () => {
  const tab = opened("browser");
  await tab.answer();
  tab.section.press({ does: "route", key: "GET /admin/config" });
  tab.section.press({ does: "filter", text: "download" });
  let view = tab.last();
  assert.equal(view.filter, "download");
  assert.equal(view.count, "2 of 3");
  assert.equal(view.opened, null, "typing closes the opened route, as the sketch does");
  assert.deepEqual(
    view.groups.map((group) => [group.name, group.open]),
    [["Downloads", true]],
  );
  tab.section.press({ does: "filter", text: "teleport" });
  view = tab.last();
  assert.deepEqual(view.groups, []);
  assert.equal(view.count, "0 of 3");
  assert.equal(view.empty, 'No route matches "teleport".');
  // The other tab starts with an empty filter.
  tab.section.press({ does: "tab", tab: "settings" });
  view = tab.last();
  assert.equal(view.tab, "settings");
  assert.equal(view.filter, "");
  assert.equal(view.count, null);
});

test("e2_4_a_route_opens_with_its_first_answer_and_the_answers_switch", async () => {
  const tab = opened("browser");
  await tab.answer();
  tab.section.press({ does: "group", name: "Downloads" });
  tab.section.press({ does: "route", key: "POST /admin/downloads" });
  let view = tab.last();
  assert.equal(view.opened, "POST /admin/downloads");
  assert.equal(view.status, "202");
  tab.section.press({ does: "answer", key: "POST /admin/downloads", status: "default" });
  assert.equal(tab.last().status, "default");
  // Another route opens with its own first answer; the same one again closes.
  tab.section.press({ does: "route", key: "GET /admin/downloads" });
  view = tab.last();
  assert.deepEqual([view.opened, view.status], ["GET /admin/downloads", "200"]);
  tab.section.press({ does: "route", key: "GET /admin/downloads" });
  assert.deepEqual([tab.last().opened, tab.last().status], [null, null]);
});

test("e2_4_a_closed_section_shows_nothing_more", async () => {
  const tab = opened("browser");
  tab.section.stop();
  await tab.answer();
  assert.deepEqual(tab.views, [{ kind: "waiting" }]);
});

test("e2_4_the_settings_reference_is_read_once_with_the_description", async () => {
  const tab = opened("browser");
  // Both asked when the section opens, once each (the plan: "reads both once").
  assert.equal(tab.calls(), 1);
  assert.equal(tab.schemaCalls(), 1);
  await tab.answer();
  let view = tab.last();
  assert.equal(view.reference, "read");
  assert.deepEqual(view.sections, [], "the Routes tab shows no settings");
  tab.section.press({ does: "tab", tab: "settings" });
  view = tab.last();
  assert.deepEqual(view.groups, []);
  assert.deepEqual(
    view.sections.map((section) => [section.name, section.rows.map((row) => row.key)]),
    [
      ["[server]", ["bind", "request_monitor"]],
      ["[hf]", ["token"]],
    ],
  );
  assert.deepEqual(
    view.sections.map((section) => section.open),
    [true, false],
    "the first card open, like the route groups (decision 532)",
  );
  assert.equal(view.count, null, "the sketch shows no count on this tab");
  assert.equal(view.empty, null);
  // The filter: every word in the section, key or meaning.
  tab.section.press({ does: "filter", text: "server keep" });
  view = tab.last();
  assert.deepEqual(
    view.sections.map((section) => [section.name, section.rows.map((row) => row.key)]),
    [["[server]", ["request_monitor"]]],
  );
  tab.section.press({ does: "filter", text: "token" });
  assert.deepEqual(
    tab.last().sections.map((section) => [section.name, section.open]),
    [["[hf]", true]],
    "every card open while filtering, like the route groups",
  );
  tab.section.press({ does: "filter", text: "server keep" });
  view = tab.last();
  assert.equal(view.count, null);
  tab.section.press({ does: "filter", text: "teleport" });
  view = tab.last();
  assert.deepEqual(view.sections, []);
  assert.equal(view.empty, 'No setting matches "teleport".');
  // Back on Routes, the filter starts empty and the settings go.
  tab.section.press({ does: "tab", tab: "routes" });
  view = tab.last();
  assert.equal(view.filter, "");
  assert.deepEqual(view.sections, []);
  assert.equal(view.empty, null);
  assert.equal(tab.schemaCalls(), 1);
});

test("e2_4_a_schema_that_cannot_be_read_leaves_the_routes_working", async () => {
  const tab = opened("browser", DOCUMENT, null);
  await tab.answer();
  let view = tab.last();
  assert.equal(view.reference, "failed");
  assert.equal(view.groups.length, 2);
  tab.section.press({ does: "tab", tab: "settings" });
  view = tab.last();
  // The reason was shown by the page's calls; the tab stays empty, without "No setting matches".
  assert.deepEqual(view.sections, []);
  assert.equal(view.empty, null);
});

test("e2_4_the_settings_reference_cards_open_and_close", async () => {
  const tab = opened("browser");
  await tab.answer();
  tab.section.press({ does: "tab", tab: "settings" });
  tab.section.press({ does: "section", name: "[hf]" });
  tab.section.press({ does: "section", name: "[server]" });
  assert.deepEqual(
    tab.last().sections.map((section) => [section.name, section.open]),
    [
      ["[server]", false],
      ["[hf]", true],
    ],
  );
  // What was opened is kept when the tabs switch.
  tab.section.press({ does: "tab", tab: "routes" });
  tab.section.press({ does: "tab", tab: "settings" });
  assert.deepEqual(
    tab.last().sections.map((section) => section.open),
    [false, true],
  );
});

test("e2_4_expand_all_and_collapse_all_on_the_routes_tab", async () => {
  const tab = opened("browser");
  await tab.answer();
  let view = tab.last();
  assert.deepEqual([view.canExpand, view.canCollapse], [true, true], "the first group open, the second closed");
  tab.section.press({ does: "route", key: "GET /admin/config" });
  tab.section.press({ does: "all", open: true });
  view = tab.last();
  assert.deepEqual(
    view.groups.map((group) => group.open),
    [true, true],
  );
  assert.equal(view.opened, "GET /admin/config", "Expand all keeps the opened route");
  assert.deepEqual([view.canExpand, view.canCollapse], [false, true]);
  tab.section.press({ does: "all", open: false });
  view = tab.last();
  assert.deepEqual(
    view.groups.map((group) => group.open),
    [false, false],
  );
  assert.deepEqual([view.opened, view.status], [null, null], "Collapse all closes the opened route too");
  assert.deepEqual([view.canExpand, view.canCollapse], [true, false]);
  // While filtering every group is open, so both buttons rest.
  tab.section.press({ does: "filter", text: "download" });
  view = tab.last();
  assert.deepEqual([view.canExpand, view.canCollapse], [false, false]);
  tab.section.press({ does: "all", open: false });
  assert.deepEqual(
    tab.last().groups.map((group) => group.open),
    [true],
  );
  // Nothing matches: nothing to open or close.
  tab.section.press({ does: "filter", text: "" });
  tab.section.press({ does: "filter", text: "teleport" });
  assert.deepEqual([tab.last().canExpand, tab.last().canCollapse], [false, false]);
  // The filter cleared: the groups as they were left.
  tab.section.press({ does: "filter", text: "" });
  assert.deepEqual(
    tab.last().groups.map((group) => group.open),
    [false, false],
  );
});

test("e2_4_expand_all_and_collapse_all_on_the_settings_reference_tab", async () => {
  const tab = opened("browser");
  await tab.answer();
  tab.section.press({ does: "tab", tab: "settings" });
  tab.section.press({ does: "all", open: true });
  let view = tab.last();
  assert.deepEqual(
    view.sections.map((section) => section.open),
    [true, true],
  );
  assert.deepEqual([view.canExpand, view.canCollapse], [false, true]);
  assert.deepEqual(
    view.groups.map((group) => group.open),
    [],
    "the routes' groups are not touched",
  );
  tab.section.press({ does: "all", open: false });
  view = tab.last();
  assert.deepEqual(
    view.sections.map((section) => section.open),
    [false, false],
  );
  assert.deepEqual([view.canExpand, view.canCollapse], [true, false]);
  tab.section.press({ does: "tab", tab: "routes" });
  assert.deepEqual(
    tab.last().groups.map((group) => group.open),
    [true, false],
    "the route groups as they were",
  );
  // A schema not read: nothing to open or close on that tab.
  const failed = opened("browser", DOCUMENT, null);
  await failed.answer();
  failed.section.press({ does: "tab", tab: "settings" });
  assert.deepEqual([failed.last().canExpand, failed.last().canCollapse], [false, false]);
  failed.section.press({ does: "all", open: true });
  assert.deepEqual(failed.last().sections, []);
});

/** The section opened in `mode` with Try it's sends kept (each signal, by address); the views. */
async function trying(mode: "browser" | "panel") {
  const views: ApiView[] = [];
  const signals: [string, AbortSignal][] = [];
  const deps: ApiDeps = {
    describe: () => Promise.resolve(DOCUMENT),
    schema: () => Promise.resolve(SCHEMA),
    tryIt: {
      send(_method, address, _headers, signal) {
        signals.push([address, signal]);
        return new Promise(() => undefined);
      },
      copy: () => undefined,
      signedIn: () => true,
      revision: () => Promise.resolve(undefined),
      changed: () => undefined,
    },
  };
  const section = openApi(mode, deps, (view) => views.push(view));
  await new Promise((resolve) => setTimeout(resolve, 0));
  const last = (): Extract<ApiView, { kind: "shown" }> => {
    const view = views.at(-1);
    assert.equal(view?.kind, "shown");
    return view as Extract<ApiView, { kind: "shown" }>;
  };
  return { section, views, signals, last };
}

test("e2_4_try_it_opens_under_the_opened_route_and_stops_when_it_or_the_screen_changes", async () => {
  const { section, signals, last } = await trying("browser");
  // Only under the opened route.
  section.press({ does: "try", key: "GET /admin/config" });
  assert.equal(last().trying, null);
  section.press({ does: "route", key: "GET /admin/config" });
  section.press({ does: "try", key: "GET /admin/config" });
  assert.equal(last().trying?.key, "GET /admin/config");
  assert.equal(last().trying?.address, "/admin/config");
  section.press({ does: "try-send" });
  assert.equal(last().trying?.sending, true);
  // Another answer tab keeps it; closing the route stops it.
  section.press({ does: "answer", key: "GET /admin/config", status: "default" });
  assert.equal(last().trying?.sending, true);
  section.press({ does: "route", key: "GET /admin/config" });
  assert.equal(signals[0]?.[1].aborted, true);
  assert.equal(last().trying, null);
  // The filter, the tab and Collapse all close the route, and Try it with it; Close too.
  for (const leave of [{ does: "filter", text: "config" }, { does: "tab", tab: "settings" }, { does: "all", open: false }, { does: "try-close" }] as const) {
    section.press({ does: "tab", tab: "routes" });
    section.press({ does: "group", name: "Settings" });
    section.press({ does: "route", key: "GET /admin/config" });
    section.press({ does: "try", key: "GET /admin/config" });
    section.press({ does: "try-send" });
    section.press(leave);
    assert.equal(signals.at(-1)?.[1].aborted, true, leave.does);
    assert.equal(last().trying, null, leave.does);
  }
  // A POST this description marks as changing no settings: opened since 17.3, asked lightly.
  section.press({ does: "group", name: "Downloads" });
  section.press({ does: "route", key: "POST /admin/downloads" });
  section.press({ does: "try", key: "POST /admin/downloads" });
  assert.equal(last().trying?.kind, "light");
  // Leaving the screen stops it.
  section.press({ does: "route", key: "GET /admin/downloads" });
  section.press({ does: "try", key: "GET /admin/downloads" });
  section.press({ does: "try-send" });
  section.stop();
  assert.equal(signals.at(-1)?.[0], "/admin/downloads");
  assert.equal(signals.at(-1)?.[1].aborted, true);
});

test("e2_4_try_it_inside_workshops_panel_there_is_none", async () => {
  const { section, signals, views } = await trying("panel");
  section.press({ does: "route", key: "GET /admin/config" });
  section.press({ does: "try", key: "GET /admin/config" });
  section.press({ does: "try-send" });
  assert.deepEqual(views, [{ kind: "panel", line: PANEL_LINE }]);
  assert.equal(signals.length, 0);
});
