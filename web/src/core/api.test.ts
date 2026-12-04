// The page's calls (api.ts): a quiet call gives the answer as it came, and
// the JSON of a successful answer is read without any notice, for calls
// whose failure changes nothing on the page (S-20.10). Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  KEY_REFUSED,
  NOT_SIGNED_IN,
  THIS_COMPUTER_ONLY,
  announce,
  connect,
  envelopeMessage,
  fileInBrowser,
  inBrowserOnly,
  jsonOf,
  readHere,
  stopGateway,
  send,
  tryRoute,
  unreadable,
} from "./api.ts";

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

/** What Try it's sender gave `fetch`: the address and the request's settings. */
interface Fetched {
  readonly address: string;
  readonly init: RequestInit;
}

/** Puts a stand-in for `fetch` answering `status` with `body`; gives what it was asked. */
function standInFetch(status: number, body: string, headers: Record<string, string> = {}): Fetched[] {
  const asked: Fetched[] = [];
  globalThis.fetch = (input: string | URL | Request, init?: RequestInit) => {
    asked.push({ address: String(input), init: init ?? {} });
    return Promise.resolve(new Response(status === 204 ? null : body, { status, headers }));
  };
  return asked;
}

test("e2_4_s20_5_try_it_sends_only_in_a_browser_and_never_a_key", async () => {
  const own = globalThis.fetch;
  try {
    const bridged: string[] = [];
    const bridge = (method: string, path: string) => {
      bridged.push(`${method} ${path}`);
      return Promise.resolve({ status: 200, body: "{}", contentType: "application/json" });
    };
    const asked = standInFetch(200, '{"object":"list","data":[]}', { "content-type": "application/json", etag: '"3f2a"' });
    const stop = new AbortController();
    // Inside Workshop's panel: nothing is sent, by either way.
    connect("panel", bridge);
    assert.equal(await tryRoute("GET", "/v1/models", {}, stop.signal), undefined);
    assert.equal(asked.length, 0);
    assert.equal(bridged.length, 0);
    // In a browser: the page's own address, its cookie, never a stored answer, never a key header.
    connect("browser", bridge);
    const answer = await tryRoute("GET", "/v1/models", { "X-Team": "a", Authorization: "Bearer k", "x-api-key": "k", cookie: "c=1", "X-API-KEY": "k" }, stop.signal);
    assert.equal(answer?.status, 200);
    assert.equal(answer?.body, '{"object":"list","data":[]}');
    assert.equal(answer?.contentType, "application/json");
    assert.equal(answer?.etag, '"3f2a"');
    assert.equal(answer?.bytes, 27);
    assert.ok(typeof answer?.ms === "number" && answer.ms >= 0);
    assert.equal(asked.length, 1);
    assert.equal(asked[0]?.address, "/v1/models");
    assert.equal(asked[0]?.init.method, "GET");
    assert.equal(asked[0]?.init.credentials, "same-origin");
    assert.equal(asked[0]?.init.cache, "no-store");
    assert.equal(asked[0]?.init.redirect, "manual", "a redirect is never followed");
    assert.equal(asked[0]?.init.signal, stop.signal);
    assert.equal(asked[0]?.init.body, undefined);
    assert.deepEqual(asked[0]?.init.headers, { "X-Team": "a" });
    assert.equal(bridged.length, 0, "Try it never goes through the page's other calls");
    // Each Send is a call of its own: answers are never shared.
    await tryRoute("GET", "/v1/models", {}, stop.signal);
    assert.equal(asked.length, 2);
    // Only the page's own address, only reading requests in this first version. A part that is
    // `.` or `..` (in any spelling the browser reads so) would step to another route.
    const steps = ["/v1/models/../admin/config", "/v1/models/./x", "/v1/models/%2e%2E/admin", "/v1/models/.%2e", "/v1/models/%2E", "/v1/models/x/..?a=b"];
    for (const address of [...steps, "//evil.example/x", "https://evil.example/x", "/\\evil.example", "v1/models", ""]) {
      assert.equal(await tryRoute("GET", address, {}, stop.signal), undefined, address);
    }
    assert.equal(asked.length, 2);
    // Never stopping the Gateway, never a method the description does not use (decision 537).
    assert.equal(await tryRoute("POST", "/shutdown", {}, stop.signal), undefined);
    assert.equal(await tryRoute("POST", "/shutdown?x=1", {}, stop.signal), undefined);
    for (const method of ["TRACE", "OPTIONS", "CONNECT", "get"]) {
      assert.equal(await tryRoute(method, "/v1/models", {}, stop.signal), undefined, method);
    }
    assert.equal(asked.length, 2);
    // A HEAD is reading (decision 543).
    assert.equal((await tryRoute("HEAD", "/v1/models", {}, stop.signal))?.status, 200);
    // A stopped request gives nothing.
    stop.abort();
    assert.equal(await tryRoute("GET", "/v1/models", {}, stop.signal), undefined);
    // Dots elsewhere, and in the query, are fine.
    assert.equal((await tryRoute("GET", "/v1/models/Qwen3.5..x?q=..", {}, new AbortController().signal))?.status, 200);
    // A redirect, not followed: the browser gives no status, so it says so.
    globalThis.fetch = () =>
      Promise.resolve({ type: "opaqueredirect", status: 0, headers: new Headers(), arrayBuffer: () => Promise.resolve(new ArrayBuffer(0)) } as unknown as Response);
    const redirect = await tryRoute("GET", "/config", {}, new AbortController().signal);
    assert.equal(redirect?.redirect, true);
    assert.equal(redirect?.status, 0);
    // No answer: status 0.
    globalThis.fetch = () => Promise.reject(new TypeError("Failed to fetch"));
    assert.equal((await tryRoute("GET", "/v1/models", {}, new AbortController().signal))?.status, 0);
  } finally {
    globalThis.fetch = own;
  }
});

test("e2_4_s2_12_try_it_sends_a_change_with_its_json_body_and_never_a_typed_key", async () => {
  const own = globalThis.fetch;
  try {
    const asked = standInFetch(200, '{"staged":[],"revision":"8c1d"}', { "content-type": "application/json" });
    const stop = new AbortController();
    connect("browser");
    // A change: its JSON body, as JSON.
    const body = '{\n  "log_level": "debug",\n  "api_key": "***"\n}';
    const answer = await tryRoute("PATCH", "/admin/settings/server?revision=3f2a", { "If-Match": '"3f2a"' }, stop.signal, body);
    assert.equal(answer?.status, 200);
    assert.equal(asked[0]?.init.method, "PATCH");
    assert.equal(asked[0]?.init.body, body);
    assert.deepEqual(asked[0]?.init.headers, { "If-Match": '"3f2a"', "content-type": "application/json" });
    for (const method of ["POST", "PUT", "DELETE"]) {
      assert.equal((await tryRoute(method, "/admin/aliases/chat", {}, stop.signal))?.status, 200, method);
    }
    assert.equal(asked.length, 4);
    // The sender checks again itself: a key typed anywhere, a body that is not JSON, a body on a read.
    const typedKeys = ['{"api_key":"sk-typed"}', '{"api_key":"***","api_key":"sk-typed"}', '{"headers":{"X-Team":"t"}}', '[{"token":"t"}]', "{bad", ""];
    typedKeys.push('{"apiKey":"k"}', '{"x-api-key":"k"}', '{"accessToken":"t"}', '{"extra_headers":{"a":"b"}}', '{"environment":{"A":"1"}}');
    for (const typed of typedKeys) {
      assert.equal(await tryRoute("PATCH", "/admin/endpoints/openai", {}, stop.signal, typed), undefined, typed);
    }
    // The description's writeOnly names, as the builder checks them: no weaker here.
    assert.equal(await tryRoute("PUT", "/admin/secrets/x", {}, stop.signal, '{"value":"sk-typed"}', ["value"]), undefined);
    assert.equal(await tryRoute("GET", "/v1/models", {}, stop.signal, "{}"), undefined);
    assert.equal(asked.length, 4);
  } finally {
    globalThis.fetch = own;
  }
});

test("e2_4_try_it_the_sender_sends_chats_whole", async () => {
  // The owner's decision 537, rule 5, checked again here whatever built the body.
  const own = globalThis.fetch;
  try {
    const asked = standInFetch(200, '{"object":"chat.completion"}', { "content-type": "application/json" });
    const stop = new AbortController();
    connect("browser");
    const whole = '{\n  "model": "m",\n  "stream": false\n}';
    assert.equal((await tryRoute("POST", "/v1/chat/completions", {}, stop.signal, whole))?.status, 200);
    assert.equal(asked[0]?.init.body, whole);
    // A chat must say stream false; nothing else is sent.
    for (const body of ['{"model":"m"}', '{"stream":true}', '{"stream":"false"}', '{"stream":null}', '{"stream":false,"stream":true}']) {
      assert.equal(await tryRoute("POST", "/v1/chat/completions", {}, stop.signal, body), undefined, body);
      assert.equal(await tryRoute("POST", "/v1/chat/completions?x=1", {}, stop.signal, body), undefined, body);
    }
    // Any other body asking for a stream is refused too.
    assert.equal(await tryRoute("POST", "/v1/tools/web_search", {}, stop.signal, '{"query":"q","stream":true}'), undefined);
    assert.equal((await tryRoute("POST", "/v1/tools/web_search", {}, stop.signal, '{"query":"q"}'))?.status, 200);
    assert.equal(asked.length, 2);
  } finally {
    globalThis.fetch = own;
  }
});

test("s21_10_s20_36_decision_575_the_logs_zip_is_fetched_in_a_browser_only_with_the_gateways_file_name", async () => {
  const own = globalThis.fetch;
  try {
    const bridged: string[] = [];
    const bridge = (method: string, path: string) => {
      bridged.push(`${method} ${path}`);
      return Promise.resolve({ status: 200, body: "{}", contentType: "application/json" });
    };
    const zip = 'attachment; filename="runvil-gateway-logs-20261127-132245.zip"';
    const asked = standInFetch(200, "PK", { "content-type": "application/zip", "content-disposition": zip });
    // Inside Workshop's panel: nothing is asked, by either way.
    connect("panel", bridge);
    assert.equal(await fileInBrowser("/admin/logs/export"), undefined);
    assert.equal(asked.length + bridged.length, 0);
    connect("browser", bridge);
    const got = await fileInBrowser("/admin/logs/export");
    assert.ok(got !== undefined && "file" in got);
    assert.equal(got.name, "runvil-gateway-logs-20261127-132245.zip");
    assert.equal(await got.file.text(), "PK");
    assert.equal(asked[0]?.address, "/admin/logs/export");
    assert.equal(asked[0]?.init.credentials, "same-origin");
    assert.equal(asked[0]?.init.cache, "no-store");
    assert.equal(asked[0]?.init.headers, undefined, "no key header");
    assert.equal(bridged.length, 0);
    // A second export while one runs: the Gateway's message, as text (S-21.10).
    const busy = '{"error":{"message":"A log export is already running. Wait for it to finish and try again.","code":"log_export_running"}}';
    standInFetch(429, busy, { "content-type": "application/json" });
    assert.deepEqual(await fileInBrowser("/admin/logs/export"), { words: "A log export is already running. Wait for it to finish and try again." });
    standInFetch(500, "<html>", { "content-type": "text/html" });
    assert.deepEqual(await fileInBrowser("/admin/logs/export"), { words: unreadable(500) });
    // A file name that is not a plain one is not used.
    for (const header of ['attachment; filename="../evil.zip"', "attachment", 'attachment; filename="a b<.zip"']) {
      standInFetch(200, "PK", { "content-disposition": header });
      const named = await fileInBrowser("/admin/logs/export");
      assert.ok(named !== undefined && "file" in named);
      assert.equal(named.name, null, header);
    }
    // No answer: the banner's words.
    globalThis.fetch = () => Promise.reject(new Error("offline"));
    const lost = await fileInBrowser("/admin/logs/export");
    assert.ok(lost !== undefined && "words" in lost);
  } finally {
    globalThis.fetch = own;
  }
});

test("s20_28_only_the_stop_sender_may_send_shutdown_in_a_browser", async () => {
  const sent: string[] = [];
  connect("browser", (method, path, body) => {
    sent.push(`${method} ${path} ${body ?? ""}`);
    return Promise.resolve({ status: 202, body: "", contentType: null });
  });
  // The page's other calls and Try it still never send it.
  await assert.rejects(send("POST", "/shutdown", null), /only \/admin\/ routes/);
  assert.equal(await tryRoute("POST", "/shutdown", {}, new AbortController().signal), undefined);
  assert.deepEqual(sent, []);
  const answer = await stopGateway();
  assert.equal(answer?.status, 202);
  assert.deepEqual(sent, ["POST /shutdown "]);
  // Once accepted the page asks for nothing more.
  assert.equal(await send("GET", "/admin/config", null), undefined);
  assert.equal(await stopGateway(), undefined);
  assert.deepEqual(sent, ["POST /shutdown "]);
});

test("s20_28_in_workshops_panel_the_stop_sender_sends_nothing", async () => {
  const sent: string[] = [];
  connect("panel", (method, path) => {
    sent.push(`${method} ${path}`);
    return Promise.resolve({ status: 202, body: "", contentType: null });
  });
  assert.equal(await stopGateway(), undefined);
  assert.deepEqual(sent, []);
});
