// The API section's controller (controller.ts, E-2.4, C-8.4, decisions 512
// and 519): inside Workshop's panel only the one line and no call at all;
// in a browser the description read once, the first group open, every group
// open while filtering with "n of N", a route opened with its first answer,
// the answers switched, and "No route matches …". Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type ApiDeps, type ApiView, PANEL_LINE, openApi } from "./controller.ts";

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

/** The section opened in `mode` against a fake description; its views and calls. */
function opened(mode: "browser" | "panel", answer: unknown = DOCUMENT) {
  const views: ApiView[] = [];
  let calls = 0;
  let release: (value: unknown) => void = () => undefined;
  const deps: ApiDeps = {
    describe() {
      calls += 1;
      return new Promise((resolve) => {
        release = resolve;
      });
    },
  };
  const section = openApi(mode, deps, (view) => views.push(view));
  return {
    section,
    views,
    calls: () => calls,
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
  panel.section.press({ does: "filter", text: "download" });
  assert.equal(panel.views.length, 1);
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
