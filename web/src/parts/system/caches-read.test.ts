// Reading the cache routes' answers (caches-read.ts, S-20.33): the shapes of
// docs/openapi.json for `GET /admin/caches` (S-19.36), `GET
// /admin/caches/{key}` (S-19.37) and `POST /admin/caches/clear` (S-19.38),
// a bad field read as empty and never breaking the card. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { readCaches, readCleared, readEntries } from "./caches-read.ts";

const RUNTIME = {
  key: "gateway_runtime",
  group: "gateway",
  opt_in: false,
  paths: ["C:\\Users\\me\\.runvil\\runtime"],
  measured_paths: ["C:\\Users\\me\\.runvil\\runtime"],
  size_bytes: 52_428_800,
  entry_count: 2,
  system_disk_bytes: null,
  present: true,
  clearable: true,
  clear_size_bytes: 41_000_000,
  clear_entry_count: 1,
  blocked_reason: null,
};

const LIST = {
  caches: [RUNTIME],
  total_bytes: 7_174_759_885,
  clearable_bytes: 52_428_800,
  free_bytes: 120_259_084_288,
  total_disk_bytes: 511_101_108_224,
  refreshing: false,
};

const READ_RUNTIME = {
  key: "gateway_runtime",
  group: "gateway",
  paths: ["C:\\Users\\me\\.runvil\\runtime"],
  measuredPaths: ["C:\\Users\\me\\.runvil\\runtime"],
  size: 52_428_800,
  entries: 2,
  present: true,
  clearable: true,
  clearSize: 41_000_000,
  blocked: null,
};

test("s20_33_s19_36_the_cache_sizes_read_every_row_and_the_free_space", () => {
  assert.deepEqual(readCaches(LIST), { rows: [READ_RUNTIME], total: 7_174_759_885, free: 120_259_084_288, refreshing: false });
  // A bad field reads as empty; a row without a key is left out.
  const odd = readCaches({
    caches: [{ ...RUNTIME, paths: "C:\\x", size_bytes: -3, blocked_reason: 7, clearable: "yes" }, { group: "gateway" }, null],
    total_bytes: "many",
    free_bytes: null,
    refreshing: true,
  });
  assert.deepEqual(odd, {
    rows: [{ ...READ_RUNTIME, paths: [], size: 0, blocked: null, clearable: false }],
    total: null,
    free: null,
    refreshing: true,
  });
  assert.deepEqual(readCaches({ caches: "none" }), { rows: [], total: null, free: null, refreshing: false });
  for (const bad of [undefined, null, 3, "x", []]) {
    assert.equal(readCaches(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_33_s19_37_a_breakdown_reads_its_entries_and_whether_it_was_cut_short", () => {
  assert.deepEqual(
    readEntries({
      entries: [
        { name: "models--Qwen--Qwen3-8B-GGUF", path: "C:\\hub\\models--Qwen--Qwen3-8B-GGUF", size_bytes: 5_027_782_656 },
        { path: "C:\\hub\\nameless", size_bytes: 1 },
        { name: "version.txt", path: 3, size_bytes: "1" },
      ],
      truncated: true,
    }),
    {
      entries: [
        { name: "models--Qwen--Qwen3-8B-GGUF", path: "C:\\hub\\models--Qwen--Qwen3-8B-GGUF", size: 5_027_782_656 },
        { name: "version.txt", path: "", size: 0 },
      ],
      truncated: true,
    },
  );
  assert.deepEqual(readEntries({}), { entries: [], truncated: false });
  assert.equal(readEntries(null), undefined);
});

test("s20_33_s19_38_a_clear_reads_each_result_the_total_freed_and_the_sizes_again", () => {
  assert.deepEqual(
    readCleared({
      results: [
        { key: "gateway_runtime", freed_bytes: 52_428_800, removed_entries: 1, errors: ["C:\\r\\llama-cpu-01 is in use", 4] },
        { key: "hf_hub", freed_bytes: 0, removed_entries: 0, errors: ["The Gateway never deletes from the Hugging Face cache."] },
        { freed_bytes: 3 },
      ],
      freed_bytes: 52_428_800,
      sizes: LIST,
    }),
    {
      results: [
        { key: "gateway_runtime", freed: 52_428_800, errors: ["C:\\r\\llama-cpu-01 is in use"] },
        { key: "hf_hub", freed: 0, errors: ["The Gateway never deletes from the Hugging Face cache."] },
      ],
      freed: 52_428_800,
      sizes: readCaches(LIST),
    },
  );
  assert.deepEqual(readCleared({ results: [] }), { results: [], freed: 0, sizes: undefined });
  assert.equal(readCleared("no"), undefined);
});
