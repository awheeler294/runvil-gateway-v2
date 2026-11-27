// The request monitor as the Requests tab reads it (requests.ts; S-21.15,
// S-21.21, S-21.22; the approved sketch sketches/logs.html, decision 538):
// the answers checked field by field, the first line of each prompt, and
// the words and numbers the sketch shows. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  clearQuestion,
  clockText,
  firstLine,
  fromWords,
  numbers,
  readMonitor,
  readRequest,
  requestAddress,
  secondsText,
  speedText,
  statusWords,
  tokensText,
} from "./requests.ts";

const ROW = {
  id: "mon-0123456789abcdef0123456789abcdef",
  route: "/v1/chat/completions",
  method: "POST",
  model: "qwen3-8b",
  with_key: true,
  kind: "request",
  status: "completed",
  started_at: 1795000000.125,
  updated_at: 1795000002.5,
  finished_at: 1795000002.5,
  duration_ms: 2375,
  prompt_preview: "system: Answer briefly.\n\nuser: What is the capital of France?",
  reply_preview: "Paris.",
  prompt_truncated: false,
  reply_truncated: false,
  prompt_tokens: 24,
  completion_tokens: 3,
  total_tokens: 27,
  tokens_per_second: 41.5,
  prompt_tokens_per_second: 910.2,
  decode_ms: 72.3,
  first_token_ms: 180,
  stop_reason: "stop",
  error: null,
};

const LIST = {
  status: "ready",
  server_time: 1795000010.0,
  active_model: "qwen3-8b",
  context_length: 32768,
  active_requests: 0,
  queue: { capacity: 1, active: 0, queued: 0, free: 1 },
  enabled: true,
  entries: [ROW, { ...ROW, id: "bad", status: "lost" }],
};

test("s21_21_the_monitor_read_with_a_bad_row_left_out", () => {
  const read = readMonitor(LIST);
  assert.ok(read !== undefined);
  assert.equal(read.status, "ready");
  assert.equal(read.activeModel, "qwen3-8b");
  assert.equal(read.contextLength, 32768);
  assert.deepEqual(read.queue, { capacity: 1, active: 0, queued: 0, free: 1 });
  assert.equal(read.enabled, true);
  assert.deepEqual(
    read.rows.map((row) => [row.id, row.status, row.model, row.withKey, row.promptTokens, row.tokensPerSecond]),
    [[ROW.id, "completed", "qwen3-8b", true, 24, 41.5]],
  );
  assert.equal(readMonitor({ ...LIST, entries: "no" }), undefined);
  assert.equal(readMonitor(null), undefined);
  const idle = readMonitor({ ...LIST, status: "idle", active_model: null, context_length: null, queue: null, enabled: false });
  assert.equal(idle?.queue, null);
  assert.equal(idle?.activeModel, null);
});

test("s21_22_one_row_in_full", () => {
  const full = readRequest({ ...ROW, reply: "Paris.", prompt: "user: <b>hi</b>" });
  assert.equal(full?.reply, "Paris.");
  assert.equal(full?.prompt, "user: <b>hi</b>");
  assert.equal(readRequest({ ...ROW, reply: "x", prompt: null })?.prompt, null);
  assert.equal(readRequest({ ...ROW, prompt: null }), undefined, "no reply");
  assert.equal(requestAddress("mon-ab"), "/admin/requests/mon-ab?include_prompt=true");
  assert.equal(requestAddress("a/b"), "/admin/requests/a%2Fb?include_prompt=true");
});

test("s21_15_the_first_user_line_of_each_prompt", () => {
  assert.equal(firstLine("system: Answer briefly.\n\nuser: What is the capital of France?\nAnd why?"), "user: What is the capital of France?");
  assert.equal(firstLine("\n\nassistant: hi\nuser"), "assistant: hi", "no user line: the first line");
  assert.equal(firstLine(""), "");
  assert.equal(firstLine(`user: ${"x".repeat(200)}`).length, 90);
});

test("s21_15_the_sketchs_words_and_numbers", () => {
  assert.equal(statusWords("running"), "Running");
  assert.equal(statusWords("completed"), "Done");
  assert.equal(statusWords("error"), "Failed");
  assert.equal(statusWords("cancelled"), "Stopped");
  assert.equal(fromWords(true), "A program with the key");
  assert.equal(fromWords(false), "A program on this computer, no key");
  assert.equal(secondsText(4249), "4.2 s");
  assert.equal(tokensText(28410, null), "28,410 → —");
  assert.equal(tokensText(null, null), "—");
  assert.equal(speedText(66.44), "66.4 /s");
  assert.equal(speedText(null), "—");
  const at = new Date(2026, 10, 27, 14, 2, 5).getTime() / 1000;
  assert.equal(clockText(at), "14:02:05");
  assert.equal(clearQuestion(1), "Clear the 1 finished request? Its prompt and reply are gone for good. Requests still running stay.");
  assert.equal(clearQuestion(7), "Clear the 7 finished requests? Their prompts and replies are gone for good. Requests still running stay.");
  const full = readRequest({ ...ROW, reply: "Paris.", prompt: "p" });
  assert.ok(full !== undefined);
  assert.deepEqual(numbers(full), [
    ["Status", "Done"],
    ["Stop reason", "stop"],
    ["Time", "2.4 s"],
    ["First words after", "180 ms"],
    ["Prompt tokens", "24"],
    ["Reply tokens", "3"],
    ["Total tokens", "27"],
    ["Writing speed", "41.5 tokens/s"],
    ["Reading speed", "910.2 tokens/s"],
    ["Writing time", "72 ms"],
    ["From", "A program with the key"],
    ["Monitor id", ROW.id],
  ]);
  const stopped = readRequest({ ...ROW, status: "cancelled", stop_reason: null, first_token_ms: null, reply: "", prompt: null });
  assert.equal(stopped === undefined ? "" : numbers(stopped)[0]?.[1], "Stopped (the program went away or stopped it)");
  assert.equal(stopped === undefined ? "" : numbers(stopped)[1]?.[1], "—");
});
