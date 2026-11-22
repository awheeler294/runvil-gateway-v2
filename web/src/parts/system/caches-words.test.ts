// The Caches card's words (caches-words.ts, S-20.33), as the owner's
// approved sketch (sketches/models-on-computer.html) has them: each cache's
// name, sizes, entry counts, the question's lines and what the page says
// after Clear. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { HF_KEYS, MODELS_KEY, cacheName, entriesText, freeText, freedText, questionLine, sizeText } from "./caches-words.ts";

test("s20_33_cache_names_sizes_and_counts_read_as_the_sketch_has_them", () => {
  assert.equal(cacheName("gateway_models"), "Models folder (Gateway downloads)");
  assert.equal(cacheName("gateway_runtime"), "Runtime files (Gateway)");
  assert.equal(cacheName("hf_hub"), "Hugging Face cache");
  assert.equal(cacheName("uv"), "uv (Python packages)");
  assert.equal(cacheName("something_new"), "something_new", "an unknown key reads as itself");
  assert.equal(sizeText(38_200_000_000), "38.2 GB");
  assert.equal(sizeText(132_100_000_000), "132.1 GB");
  assert.equal(sizeText(612_000_000), "612 MB");
  assert.equal(sizeText(999_600_000), "1.0 GB");
  assert.equal(sizeText(1_200_000), "1 MB");
  assert.equal(sizeText(4_400), "4 KB");
  assert.equal(sizeText(0), "0 KB");
  assert.equal(freeText(112_000_000_000), "Free space: 112.0 GB");
  assert.equal(entriesText(1), "1 entry");
  assert.equal(entriesText(0), "0 entries");
  assert.equal(entriesText(12), "12 entries");
  assert.deepEqual(HF_KEYS, ["hf_xet", "hf_assets", "hf_datasets", "hf_hub"]);
  assert.equal(MODELS_KEY, "gateway_models");
});

test("s20_33_the_question_lists_each_cache_and_the_models_folder_says_files_put_by_hand_go_too", () => {
  assert.equal(questionLine("gateway_runtime", 612_000_000), "Runtime files (Gateway) (612 MB)");
  assert.equal(
    questionLine("gateway_models", 38_200_000_000),
    "Models folder (Gateway downloads) (38.2 GB), files you put there by hand included",
  );
  assert.equal(freedText(800_000_000, 2, 0), "Freed 800 MB from 2 caches. No errors.");
  assert.equal(freedText(600_000_000, 1, 0), "Freed 600 MB from 1 cache. No errors.");
  assert.equal(freedText(0, 1, 2), "Freed 0 KB from 1 cache.");
});
