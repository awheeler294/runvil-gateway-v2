// The API screen's browser view as drawn (draw-view.ts; E-2.4, decisions 532
// and 533): "Expand all" and "Collapse all" beside the filter box, resting
// when there is nothing to open or close; the Settings reference's cards
// open and close like the route groups (▾/▸, the rows only when open);
// every value set as text. In jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { COLLAPSE_ALL, EXPAND_ALL, browserView } from "./draw-view.ts";

type Update = ReturnType<typeof browserView>;
type Shown = Parameters<Update>[0];
type Press = Parameters<Parameters<typeof browserView>[1]>[0];

const MARKUP = "[<b>tools</b>]";

const VIEW: Shown = {
  kind: "shown",
  doc: { version: "0.4.0-dev", openapi: "3.1", groups: [], total: 3 },
  newTab: "/docs",
  tab: "settings",
  filter: "",
  groups: [],
  count: null,
  empty: null,
  reference: "read",
  sections: [
    {
      name: "[server]",
      open: true,
      rows: [{ key: "bind", kind: "text", description: "The address.", required: false, defaultValue: null, allowed: "any text", applies: null, marks: [] }],
    },
    { name: MARKUP, open: false, rows: [{ key: "enabled", kind: "true / false", description: "On.", required: false, defaultValue: "false", allowed: "true or false", applies: null, marks: [] }] },
  ],
  opened: null,
  status: null,
  trying: null,
  canExpand: true,
  canCollapse: true,
};

/** The view drawn in a fresh document; what was pressed. */
function drawn(view: Shown) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  (globalThis as { document?: Document }).document = dom.window.document as unknown as Document;
  const host = dom.window.document.body as unknown as HTMLElement;
  const pressed: Press[] = [];
  const update = browserView(host, (press) => void pressed.push(press), view.newTab);
  update(view);
  return { host, pressed, update };
}

test("e2_4_expand_all_and_collapse_all_beside_the_filter_box", () => {
  const { host, pressed, update } = drawn(VIEW);
  const tools = host.querySelector(".rv-api-tools");
  assert.deepEqual(
    Array.from(tools?.children ?? []).map((child) => child.className),
    ["rv-api-tabs", "rv-api-search", "rv-api-fold", "rv-api-count"],
  );
  const buttons = Array.from(host.querySelectorAll<HTMLButtonElement>(".rv-api-fold button"));
  assert.deepEqual(
    buttons.map((one) => [one.textContent, one.type, one.disabled]),
    [
      [EXPAND_ALL, "button", false],
      [COLLAPSE_ALL, "button", false],
    ],
  );
  assert.deepEqual([EXPAND_ALL, COLLAPSE_ALL], ["Expand all", "Collapse all"]);
  buttons[0]?.click();
  buttons[1]?.click();
  assert.deepEqual(pressed, [
    { does: "all", open: true },
    { does: "all", open: false },
  ]);
  // Nothing left to open: Expand all rests; the box itself is kept.
  update({ ...VIEW, canExpand: false });
  assert.deepEqual(
    buttons.map((one) => one.disabled),
    [true, false],
  );
  assert.equal(host.querySelectorAll(".rv-api-fold button")[0], buttons[0]);
});

test("e2_4_settings_reference_cards_open_and_close_like_the_route_groups", () => {
  const { host, pressed } = drawn(VIEW);
  const heads = Array.from(host.querySelectorAll<HTMLButtonElement>(".rv-api-section > .rv-api-g-head"));
  assert.deepEqual(
    heads.map((head) => [head.tagName, head.type, head.getAttribute("aria-expanded"), head.querySelector(".rv-api-arrow")?.textContent]),
    [
      ["BUTTON", "button", "true", "▾"],
      ["BUTTON", "button", "false", "▸"],
    ],
  );
  // The rows only when open; the counts either way.
  const cards = Array.from(host.querySelectorAll(".rv-api-section"));
  assert.deepEqual(
    cards.map((card) => [card.querySelectorAll(".rv-api-setting").length, card.querySelector(".rv-api-n")?.textContent]),
    [
      [1, "1 setting"],
      [0, "1 setting"],
    ],
  );
  // A name with markup shows as plain text.
  assert.equal(heads[1]?.querySelector(".rv-api-sec-name")?.textContent, MARKUP);
  assert.equal(host.querySelector("b"), null);
  heads[1]?.click();
  assert.deepEqual(pressed, [{ does: "section", name: MARKUP }]);
});
