// The `/docs` page's start (core/docs.ts, E-2.4, decisions 520 and 521):
// only the parts marked for it are drawn, the frame's (the notices, which
// show S-20.3's words) before the Settings sections (the API view), each in
// a browser, told it is on /docs; no rail, no title bar, no hardware pills.
// The registries at run time, in jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { startDocs } from "../src/core/docs.ts";
import { type Context, type Part, docsParts, registerPart } from "../src/core/registry.ts";

const drawn: string[] = [];
const contexts: Context[] = [];

/** A part that notes it was drawn, as `name`. */
function noting(name: string): Part["mount"] {
  return (host, context) => {
    host.textContent = name;
    drawn.push(name);
    contexts.push(context);
  };
}

const notices = { slot: "screen.top", modes: ["browser", "panel"], alsoOnDocs: true, mount: noting("notices") } satisfies Part;
const bar = { slot: "screen.top", modes: ["browser", "panel"], order: 10, mount: noting("bar") } satisfies Part;
const pill = { slot: "titlebar.right", modes: ["browser"], mount: noting("pill") } satisfies Part;
const api = { slot: "settings", key: "api", label: "API", order: 90, modes: ["browser", "panel"], alsoOnDocs: true, mount: noting("api") } satisfies Part;
const system = { slot: "settings", key: "system", label: "System", order: 10, modes: ["browser"], mount: noting("system") } satisfies Part;
const panelOnly = { slot: "settings", key: "panel-only", label: "Panel", order: 5, modes: ["panel"], alsoOnDocs: true, mount: noting("panel-only") } satisfies Part;

// Signed up out of order: sections before the frame's part.
for (const part of [api, system, panelOnly, bar, pill, notices]) {
  registerPart(part);
}

test("e2_4_only_the_parts_marked_for_docs_show_there_the_frame_s_first", () => {
  assert.deepEqual(docsParts(), [notices, api]);
});

test("e2_4_the_docs_page_draws_only_its_parts_alone_in_a_browser", () => {
  const dom = new JSDOM('<!doctype html><html><body><div id="app"></div></body></html>');
  (globalThis as { document?: Document }).document = dom.window.document as unknown as Document;
  startDocs();
  const html = dom.window.document.documentElement;
  assert.equal(html.dataset["ready"], "true");
  assert.equal(html.dataset["mode"], "browser");
  const page = dom.window.document.querySelector("#app > main.rv-docs");
  assert.notEqual(page, null);
  assert.deepEqual(
    Array.from(page?.children ?? []).map((one) => [one.className, one.textContent]),
    [
      ["rv-part", "notices"],
      ["rv-part", "api"],
    ],
  );
  assert.deepEqual(drawn, ["notices", "api"]);
  assert.deepEqual(contexts, [
    { mode: "browser", onDocs: true },
    { mode: "browser", onDocs: true },
  ]);
  // None of the Settings page's frame.
  for (const frame of [".rv-rail", ".rv-titlebar", ".rv-frame"]) {
    assert.equal(dom.window.document.querySelector(frame), null, frame);
  }
});
