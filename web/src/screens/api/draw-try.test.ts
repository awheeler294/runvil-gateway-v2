// Try it as drawn (draw-try.ts; E-2.4; the approved sketch
// sketches/api-try-it.html; decisions 537 and 552): under a reading route
// the orange Try it, under a changing route the same button greyed with the
// first version's line, under a route with no Try it the dashed box with its
// reason; opened, the title, the sign-in pill and Close, the boxes by place
// with "required" and their help lines (a key header left out), Send with
// the address kept up to date while typing, "Sending…", and the answer with
// its status, plain words, time, Copy, Content-Type, size, ETag and body.
// Every value set as text. In jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { FIRST_VERSION, READING_HINT, tryPart } from "./draw-try.ts";

type RouteRow = Parameters<typeof tryPart>[0];
type TryView = NonNullable<Parameters<typeof tryPart>[1]>;
type Press = Parameters<Parameters<typeof tryPart>[2]>[0];
type TryBox = RouteRow["boxes"][number];

/** A box for `name` in `place`. */
function box(place: TryBox["place"], name: string, extra: Partial<TryBox> = {}): TryBox {
  return { id: `${place}:${name}`, name, place, required: place === "path", help: "", value: "", secret: false, ...extra };
}

/** The routes drawn, as the description reader gives them. */
const ROUTES: Readonly<Record<string, RouteRow>> = {
  "GET /admin/hf/model/{owner}/{name}": row("GET", "/admin/hf/model/{owner}/{name}", { offered: true, kind: "reading" }, [
    box("path", "owner", { help: "The <b>owner</b>.", value: "Qwen" }),
    box("path", "name", { help: "The name.", value: "Qwen3-8B-GGUF" }),
    box("header", "X-Runvil-HF-Token", { help: "A token.", secret: true }),
  ]),
  "GET /v1/models": row("GET", "/v1/models", { offered: true, kind: "reading" }, []),
  "PUT /admin/config": row("PUT", "/admin/config", { offered: true, kind: "ask" }, []),
  "POST /shutdown": row("POST", "/shutdown", { offered: false, reason: "No Try it here: this stops the Gateway, and this page with it." }, []),
};

/** A route row. */
function row(method: string, path: string, tryIt: RouteRow["tryIt"], boxes: readonly TryBox[]): RouteRow {
  return {
    key: `${method} ${path}`,
    method,
    path,
    name: "a_route",
    group: "All",
    description: "Does something.",
    signIn: "key",
    marks: [],
    parameters: [],
    request: null,
    answers: [],
    tryIt,
    boxes,
  };
}

function route(key: string): RouteRow {
  const found = ROUTES[key];
  assert.ok(found !== undefined, key);
  return found;
}

/** `route`'s Try it part drawn in a fresh document; what was pressed. */
function drawn(row: RouteRow, trying: TryView | null) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  (globalThis as { document?: Document }).document = dom.window.document as unknown as Document;
  const pressed: Press[] = [];
  const part = tryPart(row, trying, (press) => void pressed.push(press));
  dom.window.document.body.append(part as unknown as Node);
  return { part, pressed, window: dom.window };
}

/** Try it opened on `row`, with `extra` over a fresh form. */
function opened(row: RouteRow, extra: Partial<TryView> = {}): TryView {
  const values = Object.fromEntries(row.boxes.map((box) => [box.id, box.value]));
  return { key: row.key, pill: "signed-in", boxes: row.boxes, values, address: row.path, ready: true, sending: false, answer: null, line: null, copied: false, ...extra };
}

test("e2_4_try_it_changing_routes_are_greyed_in_the_first_version", () => {
  // A reading route: the orange Try it.
  const reading = drawn(route("GET /v1/models"), null);
  const button = reading.part.querySelector<HTMLButtonElement>(".rv-try-open");
  assert.equal(button?.textContent, "Try it");
  assert.equal(button?.disabled, false);
  assert.equal(reading.part.querySelector(".rv-try-hint")?.textContent, READING_HINT);
  assert.equal(READING_HINT, "Sends a real request to this Gateway; it changes nothing.");
  button?.click();
  assert.deepEqual(reading.pressed, [{ does: "try", key: "GET /v1/models" }]);
  // A changing route: greyed, with the first version's line.
  const changing = drawn(route("PUT /admin/config"), null);
  const grey = changing.part.querySelector<HTMLButtonElement>(".rv-try-open");
  assert.equal(grey?.disabled, true);
  assert.equal(changing.part.querySelector(".rv-try-hint")?.textContent, FIRST_VERSION);
  assert.equal(FIRST_VERSION, "In the first version, Try it is for reading requests (GET) only.");
  // No Try it: the dashed box with the reason, and no button.
  const none = drawn(route("POST /shutdown"), null);
  assert.equal(none.part.className, "rv-try-none");
  assert.equal(none.part.textContent, "No Try it here: this stops the Gateway, and this page with it.");
  assert.equal(none.part.querySelector("button"), null);
});

test("e2_4_try_it_boxes_send_and_the_answer_as_the_sketch_draws_them", () => {
  const row = route("GET /admin/hf/model/{owner}/{name}");
  const { part, pressed, window } = drawn(row, opened(row, { address: "/admin/hf/model/Qwen/Qwen3-8B-GGUF" }));
  assert.equal(part.querySelector(".rv-try-title")?.textContent, "Try it");
  assert.equal(part.querySelector(".rv-try-signin")?.textContent, "Sent with this page's sign-in · no key typed or shown");
  assert.equal(part.querySelector(".rv-try-close")?.textContent, "Close");
  assert.deepEqual(
    Array.from(part.querySelectorAll(".rv-try-sec")).map((one) => one.textContent),
    ["In the address", "Headers"],
  );
  const inputs = Array.from(part.querySelectorAll<HTMLInputElement>(".rv-try-input"));
  assert.deepEqual(
    inputs.map((input) => [input.dataset["id"], input.value]),
    [
      ["path:owner", "Qwen"],
      ["path:name", "Qwen3-8B-GGUF"],
    ],
  );
  assert.equal(part.querySelectorAll(".rv-try-label .rv-api-required").length, 2);
  // Help lines as text, the first sentence.
  assert.equal(part.querySelector(".rv-try-help")?.textContent, "The <b>owner</b>.");
  assert.equal(part.querySelector(".rv-try-help b"), null);
  // The key header: no box, only the line.
  assert.ok(part.textContent?.includes("Left out: it carries a key, and keys are never typed here."));
  assert.equal(part.querySelector('[data-id="header:X-Runvil-HF-Token"]'), null);
  // Send, and the address kept up to date while typing.
  const send = part.querySelector<HTMLButtonElement>(".rv-try-send");
  assert.equal(send?.textContent, "Send");
  assert.equal(part.querySelector(".rv-try-addr")?.textContent, "GET /admin/hf/model/Qwen/Qwen3-8B-GGUF");
  const owner = inputs[0];
  assert.ok(owner !== undefined);
  owner.value = "a b";
  owner.dispatchEvent(new window.Event("input"));
  assert.equal(part.querySelector(".rv-try-addr")?.textContent, "GET /admin/hf/model/a%20b/Qwen3-8B-GGUF");
  owner.value = "";
  owner.dispatchEvent(new window.Event("input"));
  assert.equal(send?.disabled, true, "an empty address box: Send rests");
  send?.click();
  part.querySelector<HTMLButtonElement>(".rv-try-close")?.click();
  assert.deepEqual(pressed, [
    { does: "try-type", id: "path:owner", value: "a b" },
    { does: "try-type", id: "path:owner", value: "" },
    { does: "try-close" },
  ]);
});

test("e2_4_try_it_sending_then_the_answer", () => {
  const row = route("GET /v1/models");
  const sending = drawn(row, opened(row, { pill: "open", sending: true }));
  assert.equal(sending.part.querySelector(".rv-try-signin")?.textContent, "No sign-in needed");
  assert.equal(sending.part.querySelector(".rv-try-nothing")?.textContent, "This route takes nothing: just Send.");
  assert.equal(sending.part.querySelector<HTMLButtonElement>(".rv-try-send")?.disabled, true);
  assert.equal(sending.part.querySelector(".rv-try-sending")?.textContent, "Sending…");
  const answer = {
    status: "404 Not Found",
    tone: "warn" as const,
    plain: "Not found.",
    ms: "8 ms",
    facts: [
      ["Content-Type", "application/json"],
      ["Bytes received", "40"],
    ] as const,
    body: '{\n  "error": "<i>x</i>"\n}',
    why: { tone: "amber" as const, words: "The model `<i>x</i>` does not exist." },
  };
  const shown = drawn(row, opened(row, { pill: "signed-out", answer }));
  const part = shown.part;
  assert.equal(part.querySelector(".rv-try-signin")?.textContent, "Not signed in");
  assert.equal(part.querySelector(".rv-try-sending"), null);
  assert.equal(part.querySelector(".rv-try-stat")?.textContent, "404 Not Found");
  assert.ok(part.querySelector(".rv-try-stat")?.classList.contains("rv-try-warn"));
  assert.equal(part.querySelector(".rv-try-plain")?.textContent, "Not found.");
  assert.equal(part.querySelector(".rv-try-ms")?.textContent, "8 ms");
  assert.equal(part.querySelector(".rv-try-why")?.textContent, "The model `<i>x</i>` does not exist.");
  assert.ok(part.querySelector(".rv-try-why")?.classList.contains("rv-try-amber"));
  assert.deepEqual(
    Array.from(part.querySelectorAll(".rv-try-facts > span")).map((one) => one.textContent),
    ["Content-Type", "application/json", "Bytes received", "40"],
  );
  assert.equal(part.querySelector(".rv-try-body")?.textContent, '{\n  "error": "<i>x</i>"\n}');
  assert.equal(part.querySelector("i"), null);
  const copy = part.querySelector<HTMLButtonElement>(".rv-try-copy");
  assert.equal(copy?.textContent, "Copy");
  copy?.click();
  assert.deepEqual(shown.pressed, [{ does: "try-copy" }]);
  assert.equal(drawn(row, opened(row, { answer, copied: true })).part.querySelector(".rv-try-copy")?.textContent, "Copied");
  // A plain line in place of an answer (not sent, or no answer in time).
  const line = drawn(row, opened(row, { line: "No answer within 30 s: Try it stopped waiting." })).part;
  assert.equal(line.querySelector(".rv-try-line")?.textContent, "No answer within 30 s: Try it stopped waiting.");
  assert.equal(line.querySelector(".rv-try-answer"), null);
  // No body: "No body." and no Copy.
  const empty = drawn(row, opened(row, { answer: { ...answer, body: null, why: null } })).part;
  assert.equal(empty.querySelector(".rv-try-nobody")?.textContent, "No body.");
  assert.equal(empty.querySelector(".rv-try-copy"), null);
  assert.equal(empty.querySelector(".rv-try-why"), null);
});
