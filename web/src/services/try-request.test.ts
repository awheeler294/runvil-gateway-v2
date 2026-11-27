// Try it's boxes to an address, and its answer to what is shown
// (try-request.ts, E-2.4; decisions 542, 544 and 545): `/` in an address
// box sent as it is, the rest encoded, a part that is `.` or `..` never
// sent, Send resting while an address box is empty; only filled query
// boxes and headers, never a key header; the answer's status in plain
// words, the time, Content-Type, size and ETag only, the body (JSON
// pretty-printed) or "No body.", and the boxes the sketch shows for 401,
// 404 and other refusals. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { SIGNED_OUT_WHY, buildRequest, shownAnswer } from "./try-request.ts";

type TryBox = Parameters<typeof buildRequest>[1][number];

function box(place: TryBox["place"], name: string, extra: Partial<TryBox> = {}): TryBox {
  return { id: `${place}:${name}`, name, place, required: place === "path", help: "", value: "", secret: false, ...extra };
}

test("e2_4_try_it_address_from_the_boxes", () => {
  const model = [box("path", "id")];
  // `/` as it is, so org/repo:QUANT works; the rest encoded.
  assert.deepEqual(buildRequest("/v1/models/{id}", model, { "path:id": "unsloth/Qwen3-8B-GGUF:Q4_K_M" }), {
    address: "/v1/models/unsloth/Qwen3-8B-GGUF%3AQ4_K_M",
    headers: {},
    ready: true,
  });
  assert.equal(buildRequest("/v1/models/{id}", model, { "path:id": "a b?c#d&e%" }).address, "/v1/models/a%20b%3Fc%23d%26e%25");
  // An empty address box: Send rests.
  assert.equal(buildRequest("/v1/models/{id}", model, { "path:id": "  " }).ready, false);
  assert.equal(buildRequest("/v1/models/{id}", model, {}).ready, false);
  // A part that is `.` or `..` could step to another route: never sent.
  for (const value of ["..", ".", "../../admin/config", "a/../b", "a/./b", "x/.."]) {
    assert.equal(buildRequest("/v1/models/{id}", model, { "path:id": value }).ready, false, value);
  }
  // Dots inside a part are fine.
  assert.equal(buildRequest("/v1/models/{id}", model, { "path:id": "Qwen3.5..x" }).ready, true);
  // Query boxes: only filled ones, encoded, in order; headers likewise; a key header never.
  const boxes = [
    box("path", "section"),
    box("query", "revision"),
    box("query", "dry_run"),
    box("query", "filter"),
    box("header", "If-Match"),
    box("header", "X-Runvil-HF-Token", { secret: true }),
    box("header", "X-Empty"),
  ];
  const values = {
    "path:section": "tools.web_search",
    "query:revision": " 3f2a ",
    "query:dry_run": "",
    "query:filter": "a&b=c",
    "header:If-Match": '"3f2a"',
    "header:X-Runvil-HF-Token": "hf_typed",
    "header:X-Empty": " ",
  };
  assert.deepEqual(buildRequest("/admin/settings/{section}", boxes, values), {
    address: "/admin/settings/tools.web_search?revision=3f2a&filter=a%26b%3Dc",
    headers: { "If-Match": '"3f2a"' },
    ready: true,
  });
  // A route that takes nothing.
  assert.deepEqual(buildRequest("/v1/models", [], {}), { address: "/v1/models", headers: {}, ready: true });
});

const JSON_TYPE = "application/json; charset=utf-8";

test("e2_4_try_it_answer_shows_only_type_size_and_etag", () => {
  const shown = shownAnswer({ status: 200, body: '{"revision":"3f2a","a":[1]}', contentType: JSON_TYPE, etag: '"3f2a"', ms: 12.4, bytes: 27 });
  assert.deepEqual(shown, {
    status: "200 OK",
    tone: "ok",
    plain: "Done.",
    ms: "12 ms",
    facts: [
      ["Content-Type", JSON_TYPE],
      ["Bytes received", "27"],
      ["ETag", '"3f2a"'],
    ],
    // Pretty-printed, with no colours (decision 544).
    body: '{\n  "revision": "3f2a",\n  "a": [\n    1\n  ]\n}',
    why: null,
  });
  // No ETag: not shown. Text as it came; JSON that does not parse as it came.
  const text = shownAnswer({ status: 200, body: "# Qwen\n", contentType: "text/markdown", etag: null, ms: 3, bytes: 7 });
  assert.deepEqual(text.facts, [
    ["Content-Type", "text/markdown"],
    ["Bytes received", "7"],
  ]);
  assert.equal(text.body, "# Qwen\n");
  assert.equal(shownAnswer({ status: 200, body: "{bad", contentType: JSON_TYPE, etag: null, ms: 3, bytes: 4 }).body, "{bad");
  // A redirect is never followed: shown as such (the browser does not tell its status).
  const redirect = shownAnswer({ status: 0, body: "", contentType: null, etag: null, ms: 2, bytes: 0, redirect: true });
  assert.deepEqual([redirect.status, redirect.tone, redirect.plain, redirect.body, redirect.why], ["Redirect", "warn", "A redirect to another address: not followed here.", null, null]);
  // No body (a HEAD): "No body." and no type.
  const head = shownAnswer({ status: 200, body: "", contentType: null, etag: null, ms: 3, bytes: 0 });
  assert.equal(head.body, null);
  assert.deepEqual(head.facts, [
    ["Content-Type", "—"],
    ["Bytes received", "0"],
  ]);
});

test("e2_4_try_it_answer_words_by_status", () => {
  const answer = (status: number, body = "", contentType: string | null = null) => shownAnswer({ status, body, contentType, etag: null, ms: 1, bytes: body.length });
  const words = (status: number) => {
    const shown = answer(status);
    return [shown.status, shown.tone, shown.plain];
  };
  assert.deepEqual(words(200), ["200 OK", "ok", "Done."]);
  assert.deepEqual(words(202), ["202 Accepted", "ok", "Accepted."]);
  assert.deepEqual(words(400), ["400 Bad Request", "err", "The request is malformed."]);
  assert.deepEqual(words(401), ["401 Unauthorized", "err", "Not signed in."]);
  assert.deepEqual(words(404), ["404 Not Found", "warn", "Not found."]);
  assert.deepEqual(words(412), ["412 Precondition Failed", "warn", "The settings changed since you opened this."]);
  assert.deepEqual(words(422), ["422 Unprocessable Content", "err", "Refused: nothing was changed."]);
  assert.deepEqual(words(428), ["428 Precondition Required", "warn", "The revision is missing."]);
  // Others: the status and its standard name (decision 545).
  assert.deepEqual(words(409), ["409 Conflict", "err", ""]);
  assert.deepEqual(words(503), ["503 Service Unavailable", "err", ""]);
  assert.deepEqual(words(204), ["204 No Content", "ok", ""]);
  assert.deepEqual(words(299), ["299", "ok", ""]);
  // No answer.
  assert.deepEqual(words(0), ["No answer", "err", "Can't reach the Gateway. Is it running?"]);
  // A 401: the sketch's box (decision 546).
  assert.deepEqual(answer(401).why, { tone: "err", words: SIGNED_OUT_WHY });
  assert.equal(
    SIGNED_OUT_WHY,
    "You're not signed in to this page any more, so the Gateway refused it. Open Settings again from the tray, then try again. (No key is asked for here.)",
  );
  // A 404: the Gateway's message in the amber box, as text.
  const envelope = '{"error":{"message":"The model `<b>x</b>` does not exist.","type":"invalid_request_error","code":"model_not_found"}}';
  assert.deepEqual(answer(404, envelope, JSON_TYPE).why, { tone: "amber", words: "The model `<b>x</b>` does not exist." });
  // Another refusal: its message in the red box; a bare 403, S-20.6's words; none for a success.
  assert.deepEqual(answer(409, envelope, JSON_TYPE).why, { tone: "err", words: "The model `<b>x</b>` does not exist." });
  assert.deepEqual(answer(403).why, { tone: "err", words: "The Settings page works only on the computer the Gateway runs on." });
  assert.equal(answer(500, "oops", "text/plain").why, null);
  assert.equal(answer(200, envelope, JSON_TYPE).why, null);
});
