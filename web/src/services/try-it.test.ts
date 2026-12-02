// Which routes get Try it (try-it.ts, E-2.4; PLAN-TRY-IT.md "Which routes
// get Try it: the rule"; decisions 537, 540 to 552): none for stopping the
// Gateway, for routes that take a key, for endless answers and for file
// answers; anything it cannot read gets none; reading routes (GET, HEAD)
// are offered, changing ones by their marks. Key headers get no box. The
// guard over the committed description is tests/try-it-guard.test.ts.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { NO_TRY, isDryRun, tryBody, tryBoxes, tryItFor } from "./try-it.ts";

/** A small operation: `extra` over a read that answers JSON. */
function op(extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    operationId: "an_operation",
    "x-applies": "none",
    responses: { "200": { description: "Done.", content: { "application/json": { example: {} } } } },
    ...extra,
  };
}

test("e2_4_try_it_none_for_shutdown_keys_endless_and_file_answers", () => {
  // The fixed list (rule 1), whatever the route's marks say.
  assert.deepEqual(tryItFor("POST", "/shutdown", op({ "x-applies": "at_once" }), {}), { offered: false, reason: NO_TRY.stops });
  // The relay's HEAD reaches Hugging Face as its GET does: none, like the GET's file answer.
  assert.deepEqual(tryItFor("HEAD", "/admin/hf/relay/{tag}/{path}", op({ responses: { "200": { description: "Headers only." } } }), {}), {
    offered: false,
    reason: NO_TRY.file,
  });
  for (const [method, path] of [
    ["GET", "/auth"],
    ["PUT", "/admin/secrets/{name}"],
    ["PUT", "/admin/hf/token"],
    ["POST", "/admin/endpoints/{id}"],
  ] as const) {
    assert.deepEqual(tryItFor(method, path, op({ "x-applies": method === "GET" ? "none" : "staged" }), {}), { offered: false, reason: NO_TRY.key }, path);
  }
  // An endless answer on a route with no body (rule 3); with a body it is offered (sent whole later).
  const stream = { "200": { description: "Events.", content: { "text/event-stream": { example: "data: {}\n\n" } } } };
  assert.deepEqual(tryItFor("GET", "/admin/progress", op({ responses: stream }), {}), { offered: false, reason: NO_TRY.endless });
  const chat = op({ requestBody: { content: { "application/json": { example: { stream: false } } } }, responses: stream });
  assert.deepEqual(tryItFor("POST", "/v1/chat/completions", chat, {}), { offered: true, kind: "light" });
  // A file answer (rule 4, decision 552).
  for (const media of ["*/*", "application/octet-stream"]) {
    const file = { "200": { description: "A file.", content: { [media]: { example: "…" } } } };
    assert.deepEqual(tryItFor("GET", "/a/file", op({ responses: file }), {}), { offered: false, reason: NO_TRY.file }, media);
  }
  // The words, as the plan gives them.
  assert.equal(NO_TRY.stops, "No Try it here: this stops the Gateway, and this page with it.");
  assert.equal(NO_TRY.key, "No Try it here: what this route takes is a key, and keys are never typed on this page.");
  assert.equal(NO_TRY.endless, "No Try it here: this answer is a stream that never ends.");
  assert.equal(NO_TRY.file, "No Try it here: this answer is a file, not something to read here.");
});

test("e2_4_try_it_a_route_it_cannot_read_gets_no_button", () => {
  // A required parameter marked writeOnly: a key route nobody listed (rule 2).
  const keyQuery = op({ parameters: [{ name: "pass", in: "query", required: true, schema: { type: "string", writeOnly: true } }] });
  assert.deepEqual(tryItFor("GET", "/admin/new-key-route", keyQuery, {}), { offered: false, reason: NO_TRY.key });
  const keyParameter = op({ parameters: [{ name: "pass", in: "header", required: true, writeOnly: true, schema: { type: "string" } }] });
  assert.deepEqual(tryItFor("GET", "/admin/new-key-route", keyParameter, {}), { offered: false, reason: NO_TRY.key });
  // A required body field marked writeOnly, behind a reference.
  const schemas = { NewKey: { type: "object", required: ["secret_value"], properties: { secret_value: { type: "string", writeOnly: true } } } };
  const keyBody = op({ "x-applies": "staged", requestBody: { content: { "application/json": { schema: { $ref: "#/components/schemas/NewKey" } } } } });
  assert.deepEqual(tryItFor("PUT", "/admin/new-key-route", keyBody, schemas), { offered: false, reason: NO_TRY.key });
  // The same field, not required: a changing route like the others.
  const optional = { NewKey: { type: "object", properties: { secret_value: { type: "string", writeOnly: true } } } };
  assert.deepEqual(tryItFor("PUT", "/admin/new-key-route", keyBody, optional), { offered: true, kind: "ask" });
  // A stream answer that never ends.
  const endless = op({ responses: { "200": { description: "Events.", content: { "text/event-stream": {} } } } });
  assert.deepEqual(tryItFor("GET", "/admin/new-stream", endless, {}), { offered: false, reason: NO_TRY.endless });
  // A POST without x-applies, or with a mark it does not know.
  const unmarked = op();
  delete unmarked["x-applies"];
  assert.deepEqual(tryItFor("POST", "/admin/new-change", unmarked, {}), { offered: false, reason: NO_TRY.changes });
  assert.deepEqual(tryItFor("POST", "/admin/new-change", op({ "x-applies": "later" }), {}), { offered: false, reason: NO_TRY.changes });
  assert.deepEqual(tryItFor("POST", "/admin/new-change", op({ "x-applies": "staged", "x-destructive": "yes" }), {}), { offered: true, kind: "ask" });
  // Nothing readable at all.
  assert.deepEqual(tryItFor("GET", "/admin/odd", null, {}), { offered: false, reason: NO_TRY.takes });
  assert.deepEqual(tryItFor("GET", "/admin/odd", op({ responses: "none" }), {}), { offered: false, reason: NO_TRY.takes });
  const oddPlace = op({ parameters: [{ name: "x", in: "body", required: true }] });
  assert.deepEqual(tryItFor("GET", "/admin/odd", oddPlace, {}), { offered: false, reason: NO_TRY.takes });
  assert.equal(NO_TRY.changes, "No Try it here: this page can't tell what it changes.");
  // Otherwise offered: reading for GET and HEAD (decision 543), changing by the marks.
  assert.deepEqual(tryItFor("GET", "/admin/new-read", op(), {}), { offered: true, kind: "reading" });
  assert.deepEqual(tryItFor("HEAD", "/admin/new-read", op({ responses: { "200": { description: "Headers only." } } }), {}), { offered: true, kind: "reading" });
  assert.deepEqual(tryItFor("POST", "/admin/new-change", op({ "x-applies": "at_once", "x-destructive": true }), {}), { offered: true, kind: "red" });
  assert.deepEqual(tryItFor("DELETE", "/admin/new-change", op({ "x-applies": "staged" }), {}), { offered: true, kind: "ask" });
  assert.deepEqual(tryItFor("POST", "/admin/new-change", op({ "x-applies": "none" }), {}), { offered: true, kind: "light" });
});

test("e2_4_try_it_key_headers_get_no_box", () => {
  const boxes = tryBoxes(
    op({
      parameters: [
        { name: "section", in: "path", required: true, description: "One of: server, timeouts. More words.", example: "server", schema: { type: "string" } },
        { name: "revision", in: "query", required: false, description: "The revision you read. Or send it in If-Match.", example: "3f2a" },
        { name: "dry_run", in: "query", required: false, schema: { type: "boolean" } },
        { name: "X-Runvil-HF-Token", in: "header", required: false, description: "Your token.", example: "hf_example", schema: { type: "string", writeOnly: true } },
        { name: "Authorization", in: "header", required: false, example: "Bearer x" },
        { name: "x-api-key", in: "header", required: false, example: "k" },
        { name: "Cookie", in: "header", required: false, example: "c=1" },
        { name: "If-Match", in: "header", required: false, description: "The revision.", example: '"3f2a"' },
        { name: "session", in: "cookie", required: false },
      ],
    }),
  );
  assert.deepEqual(boxes, [
    { id: "path:section", name: "section", place: "path", required: true, help: "One of: server, timeouts.", value: "server", secret: false },
    // The revision starts empty: it is filled from the page's own read (decision 547), never the example.
    { id: "query:revision", name: "revision", place: "query", required: false, help: "The revision you read.", value: "", secret: false },
    { id: "query:dry_run", name: "dry_run", place: "query", required: false, help: "", value: "", secret: false },
    // Left out: it carries a key; its example is never kept.
    { id: "header:X-Runvil-HF-Token", name: "X-Runvil-HF-Token", place: "header", required: false, help: "Your token.", value: "", secret: true },
    { id: "header:Authorization", name: "Authorization", place: "header", required: false, help: "", value: "", secret: true },
    { id: "header:x-api-key", name: "x-api-key", place: "header", required: false, help: "", value: "", secret: true },
    { id: "header:Cookie", name: "Cookie", place: "header", required: false, help: "", value: "", secret: true },
    // If-Match starts empty (the sketch's).
    { id: "header:If-Match", name: "If-Match", place: "header", required: false, help: "The revision.", value: "", secret: false },
  ]);
  assert.deepEqual(tryBoxes(null), []);
});

test("e2_4_s10_24_status_model_box_starts_empty_so_try_it_reads_the_whole_status", () => {
  // A model named there would answer that model's entry, not the status.
  const model = { name: "model", in: "query", required: false, example: "Qwen/Qwen3-8B-GGUF:Q4_K_M" };
  const status = tryBoxes({ operationId: "get_status", parameters: [model] });
  assert.equal(status[0]?.value, "");
  // Another route's `model` keeps its example.
  const other = tryBoxes({ operationId: "get_load_progress", parameters: [model] });
  assert.equal(other[0]?.value, "Qwen/Qwen3-8B-GGUF:Q4_K_M");
});

test("e2_4_try_it_body_box_starts_from_the_example_with_keys_as_stars", () => {
  const schemas = {
    Patch: {
      type: "object",
      properties: {
        api_key: { type: "string", writeOnly: true },
        headers: { type: ["object", "null"] },
        nested: { $ref: "#/components/schemas/Inner" },
        list: { type: "array", items: { anyOf: [{ $ref: "#/components/schemas/Inner" }, { type: "null" }] } },
      },
    },
    Inner: { type: "object", properties: { value: { type: "string", writeOnly: true }, me: { $ref: "#/components/schemas/Inner" } } },
  };
  const example = { api_key: "sk-typed", headers: { "X-Team": "research", "X-Old": null }, nested: { value: "v-typed" }, model: "qwen" };
  const patch = op({ "x-applies": "staged", requestBody: { content: { "application/json": { schema: { $ref: "#/components/schemas/Patch" }, example } } } });
  const body = tryBody(patch, schemas);
  assert.ok(body !== null);
  // Every name the description marks writeOnly, behind references, lists and loops.
  assert.deepEqual([...body.writeOnly].sort(), ["api_key", "value"]);
  assert.equal(body.example, JSON.stringify({ api_key: "***", headers: { "X-Team": "***", "X-Old": null }, nested: { value: "***" }, model: "qwen" }, null, 2));
  // A body with no example starts as {}; a route with no JSON body has none.
  assert.equal(tryBody(op({ requestBody: { content: { "application/json": { schema: { type: "object" } } } } }), {})?.example, "{}");
  assert.equal(tryBody(op(), {}), null);
  assert.equal(tryBody(op({ requestBody: { content: { "text/plain": { example: "x" } } } }), {}), null);
  assert.equal(tryBody(null, {}), null);
  // The dry run's box is a tick box.
  const boxes = tryBoxes(op({ parameters: [{ name: "dry_run", in: "query" }, { name: "dry", in: "query" }] }));
  assert.deepEqual(boxes.map(isDryRun), [true, false]);
});

test("e2_4_try_it_chats_are_sent_whole_by_the_routes_marks", () => {
  // A route that takes a body and may answer as a stream (the chat) is sent whole (decision 537, rule 5; try-request.ts).
  const stream = { "200": { description: "A reply.", content: { "application/json": {}, "text/event-stream": {} } } };
  const chat = op({ "x-applies": "none", requestBody: { content: { "application/json": { example: { model: "m", stream: false } } } }, responses: stream });
  assert.equal(tryBody(chat, {})?.whole, true);
  assert.equal(tryBody({ ...chat, responses: { "200": { description: "", content: { "application/json": {} } } } }, {})?.whole, false);
});
