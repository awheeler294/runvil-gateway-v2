// "Fits my machine" and "Recommended" (fit.ts, S-20.17), with need = size
// × 1.2: the size guessed from the name until known, the smallest version
// of a model page, which results are hidden, and the version recommended.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { guessBytes, hiddenByFit, recommended, smallestVersion } from "./fit.ts";

const GB = 1e9;
const ARC = { card: { free: 8 * GB, total: 9 * GB }, ramFree: 12 * GB };

test("s20_17_a_size_is_guessed_from_billions_of_parameters_in_the_name", () => {
  assert.equal(guessBytes("Qwen3-4B-GGUF"), 4 * 0.6 * GB);
  assert.equal(guessBytes("Llama-3.2-1.5b-Instruct"), 0.9 * GB);
  assert.equal(guessBytes("Qwen3-30B-A3B-GGUF"), 30 * 0.6 * GB, "the first number of billions");
  assert.equal(guessBytes("gemma-3n-E4B"), null, "E4B is not a parameter count");
  assert.equal(guessBytes("bge-small-en"), null);
  assert.equal(guessBytes("Model-0B"), null);
});

test("s20_17_the_smallest_version_adds_up_one_labels_files_leaving_out_projectors_and_calibration", () => {
  const page = {
    siblings: [
      { rfilename: "Big-Q4_K_M-00001-of-00002.gguf", size: 3 * GB },
      { rfilename: "Big-Q4_K_M-00002-of-00002.gguf", lfs: { size: 3 * GB } },
      { rfilename: "Big-Q8_0.gguf", size: 10 * GB },
      { rfilename: "mmproj-F16.gguf", size: 0.1 * GB },
      { rfilename: "imatrix.gguf", size: 0.01 * GB },
      { rfilename: "README.md", size: 5 },
      { rfilename: "bad.gguf", size: "x" },
      null,
    ],
  };
  assert.equal(smallestVersion(page), 6 * GB);
  assert.equal(smallestVersion({ siblings: [{ rfilename: "x-Q4_K_M.gguf" }] }), null, "no sizes: not known");
  for (const bad of [undefined, null, {}, { siblings: {} }, { siblings: [] }]) {
    assert.equal(smallestVersion(bad), null, JSON.stringify(bad));
  }
});

test("s20_17_fits_my_machine_hides_by_guess_then_by_the_smallest_version", () => {
  // 9 GB card: a 4B guess (2.4 GB × 1.2) stays, a 30B guess (18 GB × 1.2) goes.
  assert.equal(hiddenByFit("Qwen3-4B", undefined, ARC), false);
  assert.equal(hiddenByFit("Qwen3-30B-A3B", undefined, ARC), true);
  assert.equal(hiddenByFit("no-number", undefined, ARC), false, "a name without one stays shown");
  // Once known, the smallest version decides; unreadable sizes stay shown.
  assert.equal(hiddenByFit("Qwen3-30B-A3B", 7 * GB, ARC), false);
  assert.equal(hiddenByFit("Qwen3-4B", 7.6 * GB, ARC), true, "7.6 × 1.2 exceeds 9");
  assert.equal(hiddenByFit("Qwen3-4B", 7.5 * GB, ARC), false, "7.5 × 1.2 is 9: not over");
  assert.equal(hiddenByFit("Qwen3-30B", null, ARC), false);
  // Without the card's total, nothing is hidden on a guess.
  assert.equal(hiddenByFit("Qwen3-30B", 50 * GB, { card: null, ramFree: GB }), false);
  assert.equal(hiddenByFit("Qwen3-30B", 50 * GB, { card: undefined, ramFree: undefined }), false);
  assert.equal(hiddenByFit("Qwen3-30B", 50 * GB, { card: { free: 1, total: null }, ramFree: GB }), false);
});

test("s20_17_recommended_is_the_largest_version_that_fits_the_cards_free_then_total_memory", () => {
  const versions = [{ sizeBytes: 2 * GB }, { sizeBytes: 6 * GB }, { sizeBytes: 7 * GB }, { sizeBytes: 12 * GB }];
  // 6 × 1.2 = 7.2 < 8 free; 7 × 1.2 = 8.4 is not.
  assert.equal(recommended(versions, ARC), 1);
  // Nothing below the free memory: the largest below the total.
  assert.equal(recommended([{ sizeBytes: 7 * GB }, { sizeBytes: 7.4 * GB }, { sizeBytes: 8 * GB }], ARC), 1);
  assert.equal(recommended([{ sizeBytes: 12 * GB }], ARC), null);
  assert.equal(recommended(versions, { card: null, ramFree: 64 * GB }), null, "no card: none");
  assert.equal(recommended(versions, { card: undefined, ramFree: undefined }), null);
  assert.equal(recommended(versions, { card: { free: null, total: null }, ramFree: 0 }), null, "never on a guess");
  assert.equal(recommended([], ARC), null);
});

test("s20_17_with_the_cards_free_memory_unknown_recommended_is_the_largest_below_its_total", () => {
  const versions = [{ sizeBytes: 2 * GB }, { sizeBytes: 7 * GB }, { sizeBytes: 12 * GB }];
  assert.equal(recommended(versions, { card: { free: null, total: 9 * GB }, ramFree: 0 }), 1);
  assert.equal(recommended(versions, { card: { free: 8 * GB, total: null }, ramFree: 0 }), 0, "the free memory alone still works");
  assert.equal(recommended([{ sizeBytes: 7 * GB }], { card: { free: 8 * GB, total: null }, ramFree: 0 }), null);
});
