// The links from errors to a log (log-links.ts; decision 538, the plan's
// proposed decision 5): a failed load to that model's newest log with the
// lines its error quotes, a failed start (no model output) and a failed
// Apply to the Gateway's log, other errors to none; the target kept in the
// page's memory. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  IN_PANEL,
  KEEP_MS,
  type LogSource,
  type LogTarget,
  applyTarget,
  failedLoadExtra,
  chooseSource,
  failedLoadTarget,
  linkWords,
  openLog,
  quotedLines,
  safeName,
  takeTarget,
  watchTarget,
} from "./log-links.ts";

const ERROR = 'model "Qwen/Qwen3-4B:Q4_K_M": llama-server exited during load (exit code: 1). Last output:\n\u001b[31mcudaMalloc failed: out of memory\u001b[0m\nllama_kv_cache: failed to allocate buffer\n\nmain: exiting due to model loading error';

function source(id: string, label: string, modified: number, family: LogSource["family"] = "llama-server", current = false): LogSource {
  return { id, family, label, path: `C:\\logs\\${label}`, size: 10, modified, current };
}

test("s20_36_the_safe_name_is_the_gateways", () => {
  assert.equal(safeName("Qwen/Qwen3-4B-GGUF:Q4_K_M"), "Qwen_Qwen3-4B-GGUF_Q4_K_M");
  assert.equal(safeName("a b.c-é"), "a_b.c-_");
  assert.equal(safeName("😀x"), "_x", "one character, one _");
});

test("s20_36_a_failed_loads_quoted_lines_without_colour_codes", () => {
  assert.deepEqual(quotedLines(ERROR), [
    "cudaMalloc failed: out of memory",
    "llama_kv_cache: failed to allocate buffer",
    "main: exiting due to model loading error",
  ]);
  assert.deepEqual(quotedLines("no output here"), []);
});

test("s20_36_a_failed_load_links_to_its_model_log_and_a_failed_start_to_the_gateways", () => {
  const model = failedLoadTarget("Qwen/Qwen3-4B:Q4_K_M", ERROR);
  assert.equal(model.kind, "model");
  assert.equal(linkWords(model), "Open its log");
  const start = failedLoadTarget("m", 'model "m": could not start C:\\llama\\llama-server.exe: not found');
  assert.deepEqual(start, { kind: "gateway" });
  assert.equal(linkWords(start), "Open the Gateway's log");
  assert.equal(IN_PANEL, "To see its whole log, open Settings in a browser from the tray.");
});

test("s20_36_only_an_apply_that_failed_links_to_the_gateways_log", () => {
  assert.deepEqual(applyTarget(500), { kind: "gateway" });
  assert.equal(applyTarget(503), null, "cancelled");
  assert.equal(applyTarget(422), null, "a refused setting");
  assert.equal(applyTarget(409), null, "a hand edit");
});

test("s20_36_the_newest_log_of_that_model_is_chosen_with_the_quoted_lines", () => {
  const sources = [
    source("a", "llama-Qwen_Qwen3-4B_Q4_K_M-52011.log", 100),
    source("b", "llama-Qwen_Qwen3-4B_Q4_K_M-52013.log", 200),
    source("c", "llama-Qwen_Qwen3-4B_Q4_K_M-extra-52015.log", 300),
    source("g1", "gateway.log.1", 50, "gateway"),
    source("g", "gateway.log", 400, "gateway", true),
  ];
  const chosen = chooseSource(sources, failedLoadTarget("Qwen/Qwen3-4B:Q4_K_M", ERROR));
  assert.equal(chosen.id, "b", "newest of its own, not another model's with a longer name");
  assert.deepEqual(chosen.marked, quotedLines(ERROR));
  // No log of its own: the Gateway's current log, nothing marked.
  assert.deepEqual(chooseSource(sources, failedLoadTarget("other", ERROR)), { id: "g", marked: [] });
  assert.deepEqual(chooseSource(sources, { kind: "gateway" }), { id: "g", marked: [] });
  assert.deepEqual(chooseSource([], { kind: "gateway" }), { id: null, marked: [] });
});

test("s20_36_the_target_is_kept_in_the_pages_memory_and_taken_once", () => {
  const gone: string[] = [];
  let heard = 0;
  const stop = watchTarget(() => {
    heard += 1;
  });
  const target: LogTarget = { kind: "gateway" };
  openLog(target, (address) => gone.push(address));
  assert.deepEqual(gone, ["#/logs"]);
  assert.equal(heard, 1);
  assert.deepEqual(takeTarget(), target);
  assert.equal(takeTarget(), null, "taken once");
  stop();
  openLog(target, () => undefined);
  assert.equal(heard, 1, "nothing heard after the stop");
  takeTarget();
});

test("s20_36_a_kept_target_not_taken_soon_is_dropped", () => {
  const target: LogTarget = { kind: "gateway" };
  openLog(target, () => undefined, () => 1_000);
  assert.equal(KEEP_MS, 5_000);
  assert.equal(takeTarget(() => 1_000 + KEEP_MS + 1), null, "too old: a later visit shows the default log");
  assert.equal(takeTarget(() => 1_000), null, "and it is gone");
  openLog(target, () => undefined, () => 1_000);
  assert.deepEqual(takeTarget(() => 1_000 + KEEP_MS), target, "taken in time");
});

test("s20_36_a_failed_loads_notice_links_in_a_browser_and_says_where_inside_the_panel", () => {
  const error = 'model "m": exited. Last output:\nout of memory';
  const shown = failedLoadExtra("m", error, "browser");
  assert.equal(shown.link?.label, "Open its log");
  assert.equal(shown.aside, undefined);
  assert.equal(typeof shown.link?.open, "function");
  assert.deepEqual(failedLoadExtra("m", error, "panel"), { aside: IN_PANEL });
});
