// The Local details panel's rules (details.ts, S-20.10, S-20.11): title and
// author, the "Vision" tag and "<n>k context" from `GET /admin/model-info`,
// one row with the quant, the size in GB and the fit badge, the button
// ("Load", "✓ Loaded", "Loading… n%", "Downloading… n%"), "Unload" while
// loaded, "File not found", and a failed model's error. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { NOT_REMOVED_HERE, REVEALED, contextText, detailsView, progressText, readInfo, revealBody, sizeText } from "./details.ts";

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
  removable: true,
  file: null,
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
    remove: { label: "Remove from disk", does: null },
    frees: null,
    removeNote: null,
    confirm: null,
    reveal: null,
    revealed: null,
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

test("s20_12_s20_13_remove_from_disk_says_what_it_frees_and_asks_first", () => {
  const known = { frees: 1.25 * GB, confirming: false };
  const view = detailsView(ROW, undefined, undefined, MEMORY, known);
  assert.deepEqual(view.remove, { label: "Remove from disk", does: "remove" });
  assert.equal(view.frees, "Frees 1.3 GB");
  assert.equal(view.removeNote, null);
  assert.equal(view.confirm, null);
  const asking = detailsView(ROW, undefined, undefined, MEMORY, { ...known, confirming: true });
  assert.equal(asking.confirm, "Remove Qwen3-4B-GGUF Q4_K_M from disk? This frees 1.3 GB.");
  assert.deepEqual(asking.remove, { label: "Remove from disk", does: null }, "not pressed again while it asks");
  // Not pressed before the number its question gives is known.
  const unknown = detailsView(ROW, undefined, undefined, MEMORY, { frees: undefined, confirming: true });
  assert.deepEqual(unknown.remove, { label: "Remove from disk", does: null });
  assert.equal(unknown.frees, null);
  assert.equal(unknown.confirm, null);
  // While it is sent: nothing can be pressed twice, Load and Unload neither.
  const sending = detailsView({ ...ROW, loaded: true, state: "ready" }, undefined, { kind: "remove" }, MEMORY, known);
  assert.deepEqual(sending.remove, { label: "Remove from disk", does: null });
  assert.equal(sending.confirm, null);
  assert.deepEqual(sending.button, { label: "✓ Loaded", does: null });
  assert.deepEqual(sending.unload, { label: "Unload", does: null });
});

test("s20_12_a_model_not_removable_is_greyed_with_its_note", () => {
  const kept = detailsView({ ...ROW, removable: false }, undefined, undefined, MEMORY, { frees: GB, confirming: true });
  assert.deepEqual(kept.remove, { label: "Remove from disk", does: null });
  assert.equal(kept.removeNote, NOT_REMOVED_HERE);
  assert.equal(kept.removeNote, "Stored outside the Gateway's models folder; not removed here.");
  assert.equal(kept.frees, null);
  assert.equal(kept.confirm, null, "never asked");
  // Greyed whenever `removable` is false, also with nothing downloaded (S-20.12).
  const missing = detailsView({ ...ROW, downloaded: false, removable: false }, undefined, undefined, MEMORY);
  assert.deepEqual(missing.remove, { label: "Remove from disk", does: null });
  assert.equal(missing.removeNote, NOT_REMOVED_HERE);
});

test("s20_12_remove_is_greyed_while_a_load_or_unload_of_the_model_is_pending", () => {
  const known = { frees: GB, confirming: true };
  const loading = { kind: "load", progress: null, cancelling: false } as const;
  for (const pending of [loading, { kind: "unload" } as const]) {
    const view = detailsView(ROW, undefined, pending, MEMORY, known);
    assert.deepEqual(view.remove, { label: "Remove from disk", does: null }, pending.kind);
    assert.equal(view.confirm, null, pending.kind);
  }
});

test("s20_34_s3_9_show_in_explorer_sends_the_repo_or_in_a_browser_the_first_file", () => {
  const byFile = { ...ROW, repo: null, name: "my-finetune", file: "D:\\AI\\models\\my-finetune.gguf" };
  assert.equal(revealBody(ROW, "browser"), JSON.stringify({ model: "Qwen/Qwen3-4B-GGUF:Q4_K_M" }));
  assert.equal(revealBody(ROW, "panel"), JSON.stringify({ model: "Qwen/Qwen3-4B-GGUF:Q4_K_M" }));
  assert.equal(revealBody(byFile, "browser"), JSON.stringify({ path: "D:\\AI\\models\\my-finetune.gguf", model: "my-finetune" }));
  assert.equal(revealBody(byFile, "panel"), null, "paths are not shown in Workshop's panel (S-3.9)");
  assert.equal(revealBody({ ...byFile, file: null }, "browser"), null, "no file to show");
  assert.equal(revealBody({ ...ROW, downloaded: false }, "browser"), null, "nothing on disk yet");
});

test("s20_34_the_panel_offers_show_in_explorer_and_says_when_it_opened", () => {
  assert.deepEqual(detailsView(ROW, undefined, undefined, MEMORY, undefined, { sending: false, done: false }).reveal, {
    label: "Show in Explorer",
    does: "reveal",
  });
  const sending = detailsView(ROW, undefined, undefined, MEMORY, undefined, { sending: true, done: false });
  assert.deepEqual(sending.reveal, { label: "Show in Explorer", does: null }, "not pressed twice");
  const done = detailsView(ROW, undefined, undefined, MEMORY, undefined, { sending: false, done: true });
  assert.equal(done.revealed, REVEALED);
  assert.equal(REVEALED, "File Explorer opened at the model’s file.");
  assert.equal(detailsView(ROW, undefined, undefined, MEMORY).reveal, null, "not offered");
});
