// The page's calls (api.ts): a quiet call gives the answer as it came, and
// the JSON of a successful answer is read without any notice, for calls
// whose failure changes nothing on the page (S-20.10). Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { connect, jsonOf, send } from "./api.ts";

test("s20_10_a_quiet_call_gives_the_answer_as_it_came", async () => {
  const sent: string[] = [];
  connect("browser", (method, path, body) => {
    sent.push(`${method} ${path} ${body ?? ""}`);
    return Promise.resolve({ status: 0, body: "", contentType: null });
  });
  assert.deepEqual(await send("GET", "/admin/model-info?model=a", null), { status: 0, body: "", contentType: null });
  assert.deepEqual(sent, ["GET /admin/model-info?model=a "]);
  await assert.rejects(send("GET", "/v1/models", null), /only \/admin\/ routes/);
});

test("s20_10_the_json_of_a_successful_answer_and_nothing_else", () => {
  const json = "application/json; charset=utf-8";
  assert.deepEqual(jsonOf({ status: 200, body: '{"vision":true}', contentType: json }), { vision: true });
  assert.deepEqual(jsonOf({ status: 200, body: "[]", contentType: "application/problem+json" }), []);
  for (const answer of [
    { status: 404, body: '{"error":{"message":"no"}}', contentType: json },
    { status: 200, body: "{bad", contentType: json },
    { status: 200, body: "{}", contentType: "text/html" },
    { status: 200, body: "{}", contentType: null },
    { status: 0, body: "", contentType: null },
  ]) {
    assert.equal(jsonOf(answer), undefined, JSON.stringify(answer));
  }
  assert.equal(jsonOf(undefined), undefined);
});
