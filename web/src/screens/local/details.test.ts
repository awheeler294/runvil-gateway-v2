// The Local details panel's rules (details.ts, S-20.10, S-20.11): title and
// author, the "Vision" tag and "<n>k context" from `GET /admin/model-info`,
// one row with the quant, the size in GB and the fit badge, the button
// ("Load", "✓ Loaded", "Loading… n%", "Downloading… n%"), "Unload" while
// loaded, "File not found", and a failed model's error. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { contextText, detailsView, progressText, readInfo, sizeText } from "./details.ts";

const GB = 1e9;
const MEMORY = { card: { free: 8 * GB, total: 9 * GB }, ramFree: 12 * GB };

const ROW = {
  name: "qwen3-4b",
  title: "Qwen3-4B-GGUF",
  author: "Qwen",
  quant: "Q4_K_M",
  repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M",
  downloaded: true,
  sizeBytes: 2.5 * GB,
  state: "unloaded",
  error: null,
  loaded: false,
};

test("s20_10_model_info_gives_vision_and_context_and_never_crashes_on_bad_fields", () => {
  assert.deepEqual(readInfo({ vision: true, native_context: 40_960, quant: "Q4_K_M" }), { vision: true, context: 40_960 });
  assert.deepEqual(readInfo({ vision: "yes", native_context: -1 }), { vision: false, context: null });
  assert.deepEqual(readInfo({ native_context: 1.5 }), { vision: false, context: null });
  for (const bad of [undefined, null, 3, "x", []]) {
    assert.equal(readInfo(bad), undefined, JSON.stringify(bad));
  }
  assert.equal(contextText(32_768), "32k context");
  assert.equal(contextText(40_960), "40k context");
  assert.equal(contextText(131_072), "128k context");
  assert.equal(contextText(100), "1k context");
  assert.equal(contextText(null), null);
  assert.equal(contextText(0), null);
});

test("s20_10_the_size_is_shown_in_gb", () => {
  assert.equal(sizeText(2_497_281_120), "2.5 GB");
  assert.equal(sizeText(123.4 * GB), "123 GB");
  assert.equal(sizeText(0), "0.0 GB", "size_bytes is 0 for a model not downloaded");
  assert.equal(sizeText(-1), null);
});

test("s20_11_progress_reads_loading_or_downloading_with_a_whole_percentage", () => {
  assert.equal(progressText(null), "Loading…");
  assert.equal(progressText({ phase: "loading", fraction: null }), "Loading…");
  assert.equal(progressText({ phase: "loading", fraction: 0.429 }), "Loading… 42%");
  assert.equal(progressText({ phase: "downloading", fraction: 0.999 }), "Downloading… 99%");
  assert.equal(progressText({ phase: "downloading", fraction: null }), "Downloading…");
  assert.equal(progressText({ phase: "ready", fraction: 1 }), "Loading… 100%");
  assert.equal(progressText({ phase: "unloaded", fraction: 1 }), "Loading…", "a figure left from an earlier load (S-10.22)");
  assert.equal(progressText({ phase: "failed", fraction: 1 }), "Loading…");
});

test("s20_10_a_downloaded_model_shows_its_row_badge_and_load_button", () => {
  assert.deepEqual(detailsView(ROW, { vision: true, context: 32_768 }, undefined, MEMORY), {
    name: "qwen3-4b",
    title: "Qwen3-4B-GGUF",
    author: "Qwen",
    tags: ["Vision", "32k context"],
    quant: "Q4_K_M",
    size: "2.5 GB",
    fit: { label: "Fits GPU", tone: "ok" },
    button: { label: "Load", does: "load" },
    note: null,
    unload: null,
    error: null,
  });
  const noInfo = detailsView(ROW, undefined, undefined, { card: undefined, ramFree: undefined });
  assert.deepEqual(noInfo.tags, [], "model-info failing leaves the tags out");
  assert.equal(noInfo.fit, null, "no badge before the memory is known");
});

test("s20_10_s20_11_a_loaded_model_reads_loaded_and_offers_unload", () => {
  const loaded = detailsView({ ...ROW, state: "ready", loaded: true }, undefined, undefined, MEMORY);
  assert.deepEqual(loaded.button, { label: "✓ Loaded", does: "unload" });
  assert.deepEqual(loaded.unload, { label: "Unload", does: "unload" });
  const unloading = detailsView({ ...ROW, state: "ready", loaded: true }, undefined, { kind: "unload" }, MEMORY);
  assert.deepEqual(unloading.button, { label: "✓ Loaded", does: null }, "not pressed twice");
  assert.deepEqual(unloading.unload, { label: "Unload", does: null });
});

test("s20_11_s10_9_while_loading_the_button_shows_progress_and_unload_cancels_the_load", () => {
  const pending = { kind: "load", progress: { phase: "loading", fraction: 0.5 }, cancelling: false } as const;
  assert.deepEqual(detailsView(ROW, undefined, pending, MEMORY).button, { label: "Loading… 50%", does: null });
  assert.deepEqual(detailsView(ROW, undefined, pending, MEMORY).unload, { label: "Unload", does: "unload" });
  assert.deepEqual(detailsView(ROW, undefined, { ...pending, cancelling: true }, MEMORY).unload, { label: "Unload", does: null });
  assert.deepEqual(detailsView({ ...ROW, state: "loading" }, undefined, undefined, MEMORY).unload, { label: "Unload", does: "unload" });
  assert.deepEqual(detailsView({ ...ROW, state: "loading" }, undefined, undefined, MEMORY).button, {
    label: "Loading…",
    does: null,
  });
  assert.deepEqual(detailsView({ ...ROW, state: "downloading" }, undefined, undefined, MEMORY).button, {
    label: "Downloading…",
    does: null,
  });
});

test("s20_10_a_model_not_downloaded_shows_its_size_0_and_badge_as_written_and_file_not_found_without_a_repo", () => {
  const missing = { ...ROW, downloaded: false, sizeBytes: 0 };
  const withRepo = detailsView(missing, undefined, undefined, MEMORY);
  assert.equal(withRepo.size, "0.0 GB");
  assert.deepEqual(withRepo.fit, { label: "Fits GPU", tone: "ok" });
  assert.equal(withRepo.button, null, "\"↓ Download\" comes with downloads (S-20.18)");
  assert.equal(withRepo.note, null);
  const noRepo = detailsView({ ...missing, repo: null }, undefined, undefined, MEMORY);
  assert.equal(noRepo.button, null);
  assert.equal(noRepo.note, "File not found");
});

test("s20_10_a_failed_model_shows_its_error_as_given", () => {
  const failed = detailsView({ ...ROW, state: "failed", error: "<b>out of memory</b>" }, undefined, undefined, MEMORY);
  assert.equal(failed.error, "<b>out of memory</b>");
  assert.deepEqual(failed.button, { label: "Load", does: "load" });
  assert.equal(detailsView({ ...ROW, error: "old" }, undefined, undefined, MEMORY).error, null, "only while failed");
});
