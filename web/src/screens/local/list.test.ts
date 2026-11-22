// The Local list's rules (list.ts, S-20.9): the All, Downloaded and
// Available filters and the count shown; titles cut at 30 characters with
// "…" and whole on hover; the "● Loaded" chip and "Loading…" or
// "Downloading…"; a selected row stays selected while it is listed. Node's
// own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { FILTERS, choose, countText, cut, filtered, rowStatus, rowViews } from "./list.ts";

const row = (name: string, more: Record<string, unknown> = {}) => ({
  name,
  title: name,
  author: "Qwen",
  quant: "Q4_K_M",
  repo: null,
  downloaded: true,
  sizeBytes: 1,
  state: "unloaded",
  error: null,
  loaded: false,
  removable: true,
  file: null,
  ...more,
});

const ROWS = [row("a"), row("b", { downloaded: false, sizeBytes: 0 }), row("c", { loaded: true, state: "ready" })];

test("s20_9_the_filters_are_all_downloaded_and_available_with_the_count_shown", () => {
  assert.deepEqual(
    FILTERS.map((filter) => filter.label),
    ["All", "Downloaded", "Available"],
  );
  assert.deepEqual(filtered(ROWS, "all").map((one) => one.name), ["a", "b", "c"]);
  assert.deepEqual(filtered(ROWS, "downloaded").map((one) => one.name), ["a", "c"]);
  assert.deepEqual(filtered(ROWS, "available").map((one) => one.name), ["b"]);
  assert.equal(countText(0), "0 models");
  assert.equal(countText(1), "1 model");
  assert.equal(countText(3), "3 models");
});

test("s20_9_a_title_over_30_characters_is_cut_with_an_ellipsis_and_whole_on_hover", () => {
  assert.deepEqual(cut("Qwen3-4B-GGUF"), { text: "Qwen3-4B-GGUF", whole: null });
  const thirty = "x".repeat(30);
  assert.deepEqual(cut(thirty), { text: thirty, whole: null });
  const long = "DeepSeek-V4-Flash-Vision-Exp-GGUF";
  assert.deepEqual(cut(long), { text: `${long.slice(0, 30)}…`, whole: long });
  // Cut by characters, never in the middle of one.
  const emoji = "🦙".repeat(31);
  assert.deepEqual(cut(emoji), { text: `${"🦙".repeat(30)}…`, whole: emoji });
});

test("s20_9_a_selected_row_stays_selected_while_listed_else_the_first", () => {
  assert.equal(choose(ROWS, "b"), "b");
  assert.equal(choose(ROWS, "gone"), "a", "no longer listed: the first row");
  assert.equal(choose(ROWS, null), "a");
  assert.equal(choose([], "a"), null);
});

test("s20_9_s20_11_rows_say_loaded_loading_or_downloading", () => {
  assert.equal(rowStatus(row("a"), undefined), null);
  assert.equal(rowStatus(row("a", { state: "loading" }), undefined), "Loading…");
  assert.equal(rowStatus(row("a", { state: "downloading" }), undefined), "Downloading…");
  assert.equal(rowStatus(row("a", { state: "failed" }), undefined), null);
  assert.equal(rowStatus(row("a"), { kind: "load", progress: null, cancelling: false }), "Loading…");
  assert.equal(rowStatus(row("a"), { kind: "load", progress: { phase: "downloading", fraction: 0.5 }, cancelling: false }), "Downloading…");
  assert.equal(rowStatus(row("a", { state: "ready", loaded: true }), { kind: "unload" }), null);

  const long = "L".repeat(40);
  assert.deepEqual(rowViews([row("a", { title: long }), ...ROWS.slice(1)], "c", { b: { kind: "load", progress: null, cancelling: false } }), [
    { name: "a", text: `${"L".repeat(30)}…`, whole: long, author: "Qwen", loaded: false, status: null, selected: false },
    { name: "b", text: "b", whole: null, author: "Qwen", loaded: false, status: "Loading…", selected: false },
    { name: "c", text: "c", whole: null, author: "Qwen", loaded: true, status: null, selected: true },
  ]);
});
