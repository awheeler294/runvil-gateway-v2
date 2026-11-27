// The page's calls (api.ts): a quiet call gives the answer as it came, and
// the JSON of a successful answer is read without any notice, for calls
// whose failure changes nothing on the page (S-20.10). Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { KEY_REFUSED, NOT_SIGNED_IN, THIS_COMPUTER_ONLY, announce, connect, envelopeMessage, inBrowserOnly, jsonOf, readHere, send, unreadable } from "./api.ts";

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

test("s20_4_c8_2_actions_are_told_to_workshop_only_in_its_panel", () => {
  const told: string[] = [];
  const quiet = () => Promise.resolve({ status: 0, body: "", contentType: null });
  connect("browser", quiet, (action) => told.push(`browser ${action}`));
  announce("download-started");
  connect("panel", quiet, (action) => told.push(`panel ${action}`));
  announce("download-started");
  assert.deepEqual(told, ["panel download-started"]);
});

test("s20_6_s20_15_the_error_envelopes_message_is_read_as_text", () => {
  assert.equal(envelopeMessage({ error: { message: "<b>no</b>" } }), "<b>no</b>");
  for (const bad of [undefined, null, "x", {}, { error: "x" }, { error: { message: 3 } }]) {
    assert.equal(envelopeMessage(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_15_a_stopped_call_gives_nothing_and_is_never_shown_as_a_lost_gateway", async () => {
  const signals: (AbortSignal | undefined)[] = [];
  connect("browser", (_method, _path, _body, signal) => {
    signals.push(signal);
    return Promise.resolve({ status: 0, body: "", contentType: null });
  });
  const stop = new AbortController();
  const asked = send("GET", "/admin/hf/search?filter=gguf", null, stop.signal);
  stop.abort();
  assert.equal(await asked, undefined, "its answer is dropped");
  assert.equal(signals[0], stop.signal, "the signal reaches the call");
  assert.equal(await send("GET", "/admin/hf/search", null, stop.signal), undefined, "a stopped call is not sent");
  assert.equal(signals.length, 1);
});

test("e2_4_the_description_is_read_only_in_a_browser", async () => {
  const sent: string[] = [];
  const answer = (method: string, path: string) => {
    sent.push(`${method} ${path}`);
    return Promise.resolve({ status: 200, body: '{"openapi":"3.1.0"}', contentType: "application/json" });
  };
  connect("panel", answer);
  assert.equal(await inBrowserOnly("/openapi.json"), undefined);
  assert.deepEqual(sent, [], "Workshop's proxy forwards only /admin/ routes (C-8.4)");
  connect("browser", answer);
  assert.deepEqual(await inBrowserOnly("/openapi.json"), { openapi: "3.1.0" });
  assert.deepEqual(sent, ["GET /openapi.json"]);
});

test("s20_6_s20_41_read_here_gives_s20_6s_words_for_the_caller_to_show", () => {
  // For a part that shows a failure itself (the folder window, which would hide a red notice
  // behind it); the browser spec model-folders.spec.ts checks no notice is shown.
  const json = "application/json";
  const quiet = () => Promise.resolve({ status: 0, body: "", contentType: null });
  connect("browser", quiet);
  assert.deepEqual(readHere({ status: 200, body: '{"current":"C:\\\\"}', contentType: json }), { json: { current: "C:\\" } });
  assert.deepEqual(readHere({ status: 403, body: '{"error":{"message":"<b>System directories are not browseable.</b>"}}', contentType: json }), {
    words: "<b>System directories are not browseable.</b>",
  });
  assert.deepEqual(readHere({ status: 403, body: "", contentType: null }), { words: THIS_COMPUTER_ONLY });
  assert.deepEqual(readHere({ status: 200, body: "{bad", contentType: json }), { words: unreadable(200) });
  assert.deepEqual(readHere({ status: 502, body: "<html>", contentType: "text/html" }), { words: unreadable(502) });
  assert.deepEqual(readHere({ status: 0, body: "", contentType: null }), { words: "Can't reach the Gateway. Is it running?" });
  // A 401: S-20.3's words, in each mode.
  assert.deepEqual(readHere({ status: 401, body: "", contentType: null }), { words: NOT_SIGNED_IN });
  connect("panel", quiet);
  assert.deepEqual(readHere({ status: 401, body: "", contentType: null }), { words: KEY_REFUSED });
});
