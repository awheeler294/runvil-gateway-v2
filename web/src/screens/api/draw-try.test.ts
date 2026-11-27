// Try it as drawn (draw-try.ts; E-2.4; the approved sketch
// sketches/api-try-it.html; decisions 537 and 552): under a reading route
// the orange Try it, under a changing route the same button with its line
// (since 17.3, a POST that changes no settings too, with its own), under a route with no Try it the dashed box with its
// reason; opened, the title, the sign-in pill and Close, the boxes by place
// with "required" and their help lines (a key header left out), Send with
// the address kept up to date while typing, "Sending…", and the answer with
// its status, plain words, time, Copy, Content-Type, size, ETag and body.
// Every value set as text. In jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66). Since 17.2, a changing route: the
// orange Try it asked first, the dry run as a tick box, the revision with
// "Read again", the body box with its key line and "Back to the example",
// "Send…" or "Send (dry run: changes nothing)", a body that is not JSON
// yet said at once, and the answer's list of what to fix and its links.
// "Are you sure?" is draw-sure.test.ts. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { CHANGING_HINT, LIGHT_HINT, READING_HINT, tryPart } from "./draw-try.ts";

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
  "POST /admin/reveal": row("POST", "/admin/reveal", { offered: true, kind: "light" }, []),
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
    body: null,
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
  return {
    key: row.key,
    kind: "reading",
    pill: "signed-in",
    boxes: row.boxes,
    values,
    address: row.path,
    ready: true,
    bodyError: null,
    dry: false,
    sending: false,
    answer: null,
    line: null,
    copied: false,
    confirm: null,
    ...extra,
  };
}

test("e2_4_try_it_every_offered_route_has_its_button_and_line", () => {
  // A reading route: the orange Try it.
  const reading = drawn(route("GET /v1/models"), null);
  const button = reading.part.querySelector<HTMLButtonElement>(".rv-try-open");
  assert.equal(button?.textContent, "Try it");
  assert.equal(button?.disabled, false);
  assert.equal(reading.part.querySelector(".rv-try-hint")?.textContent, READING_HINT);
  assert.equal(READING_HINT, "Sends a real request to this Gateway; it changes nothing.");
  button?.click();
  assert.deepEqual(reading.pressed, [{ does: "try", key: "GET /v1/models" }]);
  // A POST that changes no settings (17.3): the orange Try it, with its own line.
  const light = drawn(route("POST /admin/reveal"), null);
  const lightButton = light.part.querySelector<HTMLButtonElement>(".rv-try-open");
  assert.equal(lightButton?.disabled, false);
  assert.equal(light.part.querySelector(".rv-try-hint")?.textContent, LIGHT_HINT);
  assert.equal(LIGHT_HINT, "Sends a real request that changes no settings; you are asked first.");
  lightButton?.click();
  assert.deepEqual(light.pressed, [{ does: "try", key: "POST /admin/reveal" }]);
  // Opened: Send… (asked first).
  const lightRow = route("POST /admin/reveal");
  const openedLight = drawn(lightRow, opened(lightRow, { kind: "light" }));
  assert.equal(openedLight.part.querySelector(".rv-try-send")?.textContent, "Send…");
  // A changing route that asks first: the orange Try it with the changing line.
  assert.equal(drawn(route("PUT /admin/config"), null).part.querySelector(".rv-try-hint")?.textContent, CHANGING_HINT);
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

const BODY = '{\n  "log_level": "debug"\n}';

/** `PATCH /admin/settings/{section}` as the description reader gives it. */
const CHANGE_ROW: RouteRow = {
  key: "PATCH /admin/settings/{section}",
  method: "PATCH",
  path: "/admin/settings/{section}",
  name: "update_settings_section",
  group: "Settings",
  description: "Stages a change.",
  signIn: "key",
  marks: [],
  parameters: [],
  request: null,
  answers: [],
  tryIt: { offered: true, kind: "ask" },
  boxes: [
    box("path", "section", { value: "server", help: "One of: server, ui." }),
    box("query", "revision", { help: "The revision you read." }),
    box("query", "dry_run", { help: "true to check only." }),
    box("header", "If-Match", { help: "The revision." }),
  ],
  body: { example: BODY, writeOnly: ["api_key"], whole: false },
};

/** Try it opened on `CHANGE_ROW`, with `extra`. */
function changeOpened(extra: Partial<TryView> = {}): TryView {
  return {
    key: CHANGE_ROW.key,
    kind: "ask",
    pill: "signed-in",
    boxes: CHANGE_ROW.boxes,
    values: { "path:section": "server", "query:revision": "3f2a", "query:dry_run": "", "header:If-Match": "", body: BODY },
    address: "/admin/settings/server?revision=3f2a",
    ready: true,
    bodyError: null,
    dry: false,
    sending: false,
    answer: null,
    line: null,
    copied: false,
    confirm: null,
    ...extra,
  };
}

test("e2_4_try_it_changing_routes_draw_the_body_dry_run_and_revision", () => {
  // Closed: the orange Try it, asked first.
  const closed = drawn(CHANGE_ROW, null);
  assert.equal(closed.part.querySelector<HTMLButtonElement>(".rv-try-open")?.disabled, false);
  assert.equal(closed.part.querySelector(".rv-try-hint")?.textContent, CHANGING_HINT);
  assert.equal(CHANGING_HINT, "Sends a real request that changes something; you are asked first.");
  // Opened.
  const { part, pressed, window } = drawn(CHANGE_ROW, changeOpened());
  const tick = part.querySelector<HTMLInputElement>('input[type="checkbox"][data-id="query:dry_run"]');
  assert.ok(tick !== null);
  assert.equal(tick.checked, false);
  assert.equal(tick.closest("label")?.textContent, " Change nothing (dry run): only check it and show what would change");
  const revision = part.querySelector<HTMLInputElement>('.rv-try-input[data-id="query:revision"]');
  assert.equal(revision?.value, "3f2a");
  assert.equal(revision?.parentElement?.querySelector(".rv-try-help")?.textContent, "Filled in from this page's last read of the settings. Read again");
  const ifMatch = part.querySelector<HTMLInputElement>('.rv-try-input[data-id="header:If-Match"]');
  assert.equal(ifMatch?.value, "");
  assert.equal(ifMatch?.parentElement?.querySelector(".rv-try-help")?.textContent, "Or send the revision here instead; leave it empty.");
  assert.deepEqual(
    Array.from(part.querySelectorAll(".rv-try-sec")).map((one) => one.textContent),
    ["In the address", "After ? in the address", "Headers", "Request body (JSON)"],
  );
  const body = part.querySelector<HTMLTextAreaElement>("textarea.rv-try-body-box");
  assert.equal(body?.value, BODY);
  assert.equal(part.querySelector(".rv-try-body-label")?.textContent, "bodyfilled in from the example");
  assert.equal(body?.parentElement?.querySelector(".rv-try-help")?.textContent, 'A key may only be sent back as "***" (keeps the current one). Back to the example');
  const send = part.querySelector<HTMLButtonElement>(".rv-try-send");
  assert.equal(send?.textContent, "Send…");
  // Ticking the dry run: Send says so, at once.
  tick.checked = true;
  tick.dispatchEvent(new window.Event("change"));
  assert.equal(send?.textContent, "Send (dry run: changes nothing)");
  assert.equal(part.querySelector(".rv-try-addr")?.textContent, "PATCH /admin/settings/server?revision=3f2a&dry_run=true");
  // A body that is not JSON yet: said at once, Send rests.
  assert.ok(body !== null && body !== undefined);
  body.value = '{"log_level":';
  body.dispatchEvent(new window.Event("input"));
  assert.ok(part.querySelector(".rv-try-bodyerr")?.textContent?.startsWith("This is not valid JSON yet: "));
  assert.equal(send?.disabled, true);
  body.value = "{}";
  body.dispatchEvent(new window.Event("input"));
  assert.equal(part.querySelector<HTMLElement>(".rv-try-bodyerr")?.hidden, true);
  assert.equal(send?.disabled, false);
  // The links.
  for (const link of Array.from(part.querySelectorAll<HTMLButtonElement>(".rv-try-link"))) {
    link.click();
  }
  send?.click();
  assert.deepEqual(pressed, [
    { does: "try-type", id: "query:dry_run", value: "true" },
    { does: "try-type", id: "body", value: '{"log_level":' },
    { does: "try-type", id: "body", value: "{}" },
    { does: "try-reread" },
    { does: "try-reset-body" },
    { does: "try-send" },
  ]);
  // A dry run drawn ticked.
  const dry = drawn(CHANGE_ROW, changeOpened({ dry: true, values: { ...changeOpened().values, "query:dry_run": "true" } })).part;
  assert.equal(dry.querySelector<HTMLInputElement>('[data-id="query:dry_run"]')?.checked, true);
  assert.equal(dry.querySelector(".rv-try-send")?.textContent, "Send (dry run: changes nothing)");
});

test("e2_4_try_it_change_answers_show_what_to_fix_and_their_links", () => {
  const answer = {
    status: "422 Unprocessable Content",
    tone: "err" as const,
    plain: "Refused: nothing was changed.",
    ms: "4 ms",
    facts: [] as const,
    body: "{}",
    why: { tone: "err" as const, words: "What to fix:", items: [{ pointer: "/log_level", message: "Not <b>one</b> of them." }] },
  };
  const refused = drawn(CHANGE_ROW, changeOpened({ answer })).part;
  assert.deepEqual(
    Array.from(refused.querySelectorAll(".rv-try-why li")).map((one) => one.textContent),
    ["/log_level: Not <b>one</b> of them."],
  );
  assert.equal(refused.querySelector(".rv-try-why li code")?.textContent, "/log_level");
  assert.equal(refused.querySelector(".rv-try-why b"), null);
  const stale = drawn(CHANGE_ROW, changeOpened({ answer: { ...answer, why: { tone: "amber", words: "Changed.", link: { label: "Read again", after: ", check, and send again." } } } }));
  assert.equal(stale.part.querySelector(".rv-try-why")?.textContent, "Changed. Read again, check, and send again.");
  stale.part.querySelector<HTMLButtonElement>(".rv-try-why .rv-try-link")?.click();
  assert.deepEqual(stale.pressed, [{ does: "try-reread" }]);
  const staged = drawn(CHANGE_ROW, changeOpened({ answer: { ...answer, why: { tone: "good", words: "Staged." } } })).part;
  assert.ok(staged.querySelector(".rv-try-why")?.classList.contains("rv-try-good"));
});
