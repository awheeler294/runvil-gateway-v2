// The API screen's browser view as drawn (draw-view.ts; E-2.4, decisions 532
// and 533): "Expand all" and "Collapse all" beside the filter box, resting
// when there is nothing to open or close; the Settings reference's cards
// open and close like the route groups (▾/▸, the rows only when open);
// every value set as text. In jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66). Try it drawn again while a box in it
// is being typed in (a late revision read) keeps that box's focus and its
// place in the text, so the rest of the typing still lands in it (the
// one-off browser failure of 17.8's push, KNOWN-PROBLEMS.md). Node's own
// test runner.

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

type Group = Shown["groups"][number];
type Row = Group["routes"][number];
type Trying = NonNullable<Shown["trying"]>;

const PATCH = "PATCH /admin/endpoints/{id}";
const EXAMPLE = '{\n  "api_key": "***",\n  "enabled": true\n}';

/** A staged change taking a revision, a dry run and a body with a key, as `PATCH /admin/endpoints/{id}` does. */
const PATCH_ROW: Row = {
  key: PATCH,
  method: "PATCH",
  path: "/admin/endpoints/{id}",
  name: "update_endpoint",
  group: "Online",
  description: "Stages a change.",
  signIn: "key",
  marks: [],
  parameters: [],
  request: null,
  answers: [],
  tryIt: { offered: true, kind: "ask" },
  boxes: [
    { id: "path:id", name: "id", place: "path", required: true, help: "", value: "openai", secret: false },
    { id: "query:revision", name: "revision", place: "query", required: false, help: "", value: "", secret: false },
    { id: "query:dry_run", name: "dry_run", place: "query", required: false, help: "", value: "", secret: false },
  ],
  body: { example: EXAMPLE, writeOnly: ["api_key"], whole: false },
};

/** Try it opened on the route, the revision as read so far. */
function trying(revision: string): Trying {
  return {
    key: PATCH,
    kind: "ask",
    pill: "signed-in",
    boxes: PATCH_ROW.boxes,
    values: { "path:id": "openai", "query:revision": revision, "query:dry_run": "", body: EXAMPLE },
    address: `/admin/endpoints/openai?revision=${revision}`,
    ready: true,
    bodyError: null,
    dry: false,
    sending: false,
    answer: null,
    line: null,
    copied: false,
    confirm: null,
  };
}

/** The routes tab with the route opened and Try it on it. */
function tryView(revision: string): Shown {
  return {
    ...VIEW,
    tab: "routes",
    sections: [],
    groups: [{ name: "Online", open: true, size: "1 route", routes: [PATCH_ROW] }],
    opened: PATCH,
    trying: trying(revision),
  };
}

test("e2_4_s2_12_try_it_drawn_again_keeps_the_box_being_typed_in", () => {
  const { host, pressed, update } = drawn(tryView(""));
  const document = host.ownerDocument;
  // The person clicks into the body box and selects some of its text, as a browser's fill does first.
  const first = host.querySelector<HTMLTextAreaElement>(".rv-try-body-box");
  assert.ok(first !== null);
  first.focus();
  first.setSelectionRange(2, 9, "forward");
  first.scrollTop = 0;
  assert.equal(document.activeElement, first);
  // Then the revision read comes back, and Try it is drawn again: a new box, with the focus and the place kept.
  update(tryView("rev-2"));
  assert.equal(host.querySelector<HTMLInputElement>('.rv-try-input[data-id="query:revision"]')?.value, "rev-2");
  const box = host.querySelector<HTMLTextAreaElement>(".rv-try-body-box");
  assert.ok(box !== null);
  assert.notEqual(box, first);
  assert.equal(document.activeElement, box, "the body box keeps the focus");
  assert.deepEqual([box.selectionStart, box.selectionEnd, box.selectionDirection], [2, 9, "forward"], "and its place in the text");
  // The rest of the typing goes where the focus is, as the keyboard's does, and reaches Try it.
  const typed = '{"api_key": "sk-typed-in-a-test-0123"}';
  const focused = document.activeElement as HTMLTextAreaElement;
  focused.value = typed;
  focused.dispatchEvent(new (document.defaultView as Window & typeof globalThis).Event("input", { bubbles: true }));
  assert.deepEqual(pressed, [{ does: "try-type", id: "body", value: typed }]);
});

test("e2_4_try_it_drawn_again_takes_no_focus_when_none_was_in_it", () => {
  const { host, update } = drawn(tryView(""));
  const document = host.ownerDocument;
  const filter = host.querySelector<HTMLInputElement>(".rv-api-filter");
  filter?.focus();
  update(tryView("rev-2"));
  assert.equal(document.activeElement, filter);
  // The dry run's tick box keeps the focus too, with no place in a text.
  host.querySelector<HTMLInputElement>('[data-id="query:dry_run"]')?.focus();
  update(tryView("rev-3"));
  assert.equal((document.activeElement as HTMLElement | null)?.dataset["id"], "query:dry_run");
});
