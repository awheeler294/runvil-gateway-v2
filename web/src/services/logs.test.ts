// The log routes as the Logs screen reads them (logs.ts; S-20.36, S-21.5 to
// S-21.9): the list and a read are checked field by field and never crash
// on a bad answer; the address of a read; each line's colour (errors red,
// warnings amber, the model server's command line set apart); sizes and
// local times as the approved sketch writes them; `<redacted>` split out
// for its chip; the dividers' words. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  STARTED_AGAIN,
  SKIPPED,
  dividerFor,
  lineKind,
  logAddress,
  readLog,
  readSources,
  redactedParts,
  sizeText,
  whenText,
} from "./logs.ts";

const SOURCE = {
  id: "llama-server:3f9a1c27b04d6e85",
  family: "llama-server",
  label: "llama-Qwen3-4B-58001.log",
  path: "C:\\Users\\me\\.runvil\\logs\\llama-Qwen3-4B-58001.log",
  size_bytes: 48211,
  modified_at: 1795000000,
  is_current: true,
};

test("s20_36_s21_5_the_list_of_logs_is_read_and_bad_entries_are_left_out", () => {
  const read = readSources({
    sources: [SOURCE, { ...SOURCE, id: 7 }, { ...SOURCE, family: "other" }, null, { ...SOURCE, id: "gateway:1", family: "gateway", label: "gateway.log", is_current: false }],
    default_source_id: SOURCE.id,
    log_dir: "C:\\Users\\me\\.runvil\\logs",
  });
  assert.deepEqual(read, {
    sources: [
      { id: SOURCE.id, family: "llama-server", label: SOURCE.label, path: SOURCE.path, size: 48211, modified: 1795000000, current: true },
      { id: "gateway:1", family: "gateway", label: "gateway.log", path: SOURCE.path, size: 48211, modified: 1795000000, current: false },
    ],
    defaultId: SOURCE.id,
    dir: "C:\\Users\\me\\.runvil\\logs",
  });
  assert.equal(readSources({ sources: [], default_source_id: null, log_dir: "x" })?.defaultId, null);
  for (const bad of [null, [], "text", { sources: "x", default_source_id: null, log_dir: "d" }, { sources: [], log_dir: 3 }]) {
    assert.equal(readSources(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_36_s21_6_a_read_is_checked_field_by_field", () => {
  const answer = {
    status: "ok",
    reason: null,
    source_id: SOURCE.id,
    path: SOURCE.path,
    lines: ["# llama-server.exe --port 58001 --hf-token <redacted>", "main: model loaded"],
    cursor: "c1.5d2f",
    reset: true,
    reset_reason: "initial",
    dropped_bytes: 0,
    truncated_head: true,
    more_pending: false,
    size_bytes: 2954,
  };
  assert.deepEqual(readLog(answer), {
    status: "ok",
    reason: null,
    path: SOURCE.path,
    lines: answer.lines,
    cursor: "c1.5d2f",
    reset: "initial",
    dropped: 0,
    truncatedHead: true,
  });
  assert.equal(readLog({ ...answer, reset: false, reset_reason: null })?.reset, null);
  assert.equal(readLog({ ...answer, status: "empty", reason: "No log files have been written yet.", lines: [], cursor: null })?.reason, "No log files have been written yet.");
  for (const bad of [null, { ...answer, status: "maybe" }, { ...answer, lines: [1] }, { ...answer, lines: "x" }, { ...answer, cursor: 5 }]) {
    assert.equal(readLog(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_36_s21_7_the_read_address_names_the_log_and_the_cursor_encoded", () => {
  assert.equal(logAddress(null, null), "/admin/logs");
  assert.equal(logAddress("gateway:9c04", null), "/admin/logs?source=gateway%3A9c04");
  assert.equal(logAddress("gateway:9c04", "c1.ab&x"), "/admin/logs?source=gateway%3A9c04&cursor=c1.ab%26x");
});

test("s20_36_errors_red_warnings_amber_the_command_line_set_apart", () => {
  // The Gateway's own lines, as its log writes them: a time, then the level.
  assert.equal(lineKind("gateway", "2026-11-27T14:18:04.931Z ERROR gemma failed to load"), "err");
  assert.equal(lineKind("gateway", "2026-11-27T14:18:04.932Z  WARN load failed; see the log"), "warn");
  assert.equal(lineKind("gateway", "2026-11-27T14:02:11.512Z DEBUG sign-in link opened"), "dbg");
  assert.equal(lineKind("gateway", "2026-11-27T14:02:11.512Z TRACE details"), "dbg");
  assert.equal(lineKind("gateway", "2026-11-27T14:21:20.000Z  INFO model_speed model=q"), "");
  assert.equal(lineKind("gateway", "a line that failed to say its level"), "");
  // A model server's: its command line, then words that say something failed.
  assert.equal(lineKind("llama-server", "# C:\\llama\\llama-server.exe --port 52011"), "cmd");
  assert.equal(lineKind("llama-server", "cudaMalloc failed: out of memory"), "err");
  assert.equal(lineKind("llama-server", "main: exiting due to model loading error"), "err");
  assert.equal(lineKind("llama-server", "llama_model_loader: warning: something odd"), "warn");
  assert.equal(lineKind("llama-server", "main: server is listening on http://127.0.0.1:52011"), "");
});

test("s20_36_sizes_and_local_times_as_the_sketch_writes_them", () => {
  assert.equal(sizeText(0), "empty");
  assert.equal(sizeText(184320), "180 KB");
  assert.equal(sizeText(400), "0 KB");
  assert.equal(sizeText(5_000_000), "4,883 KB");
  const now = new Date(2026, 10, 27, 14, 30);
  const at = (date: Date) => Math.floor(date.getTime() / 1000);
  assert.equal(whenText(at(new Date(2026, 10, 27, 14, 22)), now), "14:22");
  assert.equal(whenText(at(new Date(2026, 10, 27, 9, 5)), now), "09:05");
  assert.equal(whenText(at(new Date(2026, 10, 26, 18, 40)), now), "Yesterday 18:40");
  assert.equal(whenText(at(new Date(2026, 10, 25, 8, 55)), now), "25 Nov 08:55");
  assert.equal(whenText(at(new Date(2025, 0, 3, 8, 55)), now), "3 Jan 2025 08:55");
});

test("s20_36_s3_15_redacted_is_split_out_for_its_chip_and_nothing_else_changes", () => {
  assert.deepEqual(redactedParts("Authorization: Bearer <redacted> and key=<redacted>"), [
    "Authorization: Bearer ",
    null,
    " and key=",
    null,
  ]);
  assert.deepEqual(redactedParts("<b>no keys</b>"), ["<b>no keys</b>"]);
  assert.deepEqual(redactedParts(""), []);
});

test("s20_36_decision_578_dividers_when_the_log_started_again_or_lines_were_skipped", () => {
  assert.equal(dividerFor("gateway", "gateway.log", "rotated"), "The Gateway started again, so a new gateway.log began here (the earlier lines are now in gateway.log.1).");
  assert.equal(dividerFor("gateway", "gateway.log.1", "truncated"), STARTED_AGAIN);
  assert.equal(dividerFor("llama-server", "llama-q-1.log", "rotated"), STARTED_AGAIN);
  assert.equal(dividerFor("llama-server", "llama-q-1.log", "initial"), null);
  assert.equal(dividerFor("llama-server", "llama-q-1.log", null), null);
  assert.equal(SKIPPED, "Some lines were skipped");
});
