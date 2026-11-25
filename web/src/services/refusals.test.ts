// A refusal read from the error envelope (refusals.ts): its status, code,
// message and the places its problems point at (E-1.5), and where the page
// shows it (decision 455). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { STALE, type Answer, pointsAtKey, readRefusal, shownIn } from "./refusals.ts";

const JSON_TYPE = "application/json";

function answer(status: number, body: unknown, contentType: string | null = JSON_TYPE): Answer {
  return { status, body: typeof body === "string" ? body : JSON.stringify(body), contentType };
}

test("s20_20_s16_27_a_refusal_keeps_its_code_message_and_where_it_points", () => {
  const refusal = readRefusal(
    answer(400, {
      error: {
        message: "an API key is needed to connect this provider",
        type: "invalid_request_error",
        code: "malformed_request",
        errors: [
          { pointer: "/api_key", message: "an API key is needed to connect this provider", hint: null },
          { pointer: 7, message: "odd" },
          null,
          { pointer: "/models/0", message: 3 },
        ],
      },
    }),
  );
  assert.deepEqual(refusal, {
    status: 400,
    code: "malformed_request",
    message: "an API key is needed to connect this provider",
    problems: [
      { pointer: "/api_key", message: "an API key is needed to connect this provider" },
      { pointer: "", message: "odd" },
      { pointer: "/models/0", message: "" },
    ],
  });
  assert.equal(pointsAtKey(refusal), true);
  assert.equal(
    pointsAtKey({ status: 422, code: "config_write_rejected", message: "x", problems: [{ pointer: "/models/0", message: "x" }] }),
    false,
  );
});

test("s20_6_only_an_envelope_with_an_error_status_is_a_refusal", () => {
  for (const bad of [
    undefined,
    answer(0, ""),
    answer(401, { error: { message: "no", code: "x" } }),
    answer(200, { error: { message: "no", code: "x" } }),
    answer(403, "", null),
    answer(500, "<html>", "text/html"),
    answer(422, "{bad"),
    answer(422, { error: { code: "x" } }),
    answer(422, { message: "no" }),
  ]) {
    assert.equal(readRefusal(bad), undefined, JSON.stringify(bad));
  }
  assert.deepEqual(readRefusal(answer(404, { error: { message: "no endpoint `groq`" } })), {
    status: 404,
    code: "",
    message: "no endpoint `groq`",
    problems: [],
  });
});

test("s20_20_s20_21_a_refusal_shows_in_the_key_box_when_open_else_as_a_red_notice", () => {
  assert.equal(shownIn(true), "key-box");
  assert.equal(shownIn(false), "notice");
  assert.equal(STALE, "The settings changed since you opened this. Check your change and save again.");
});
