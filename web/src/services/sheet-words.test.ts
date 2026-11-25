// The words of the providers list and the Remote page (sheet-words.ts,
// S-20.19, S-20.14): kind and tier words, "<n>K ctx", "Sheet generated
// <date, time> UTC", the counts and the ability chips. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  ALL_FAMILIES,
  KINDS,
  STALE_NOTE,
  abilities,
  addSelectedLabel,
  contextLabel,
  generatedLabel,
  kindCounts,
  kindWord,
  liveWord,
  modelCount,
  snapshotsLabel,
  tierWord,
} from "./sheet-words.ts";

test("s20_19_s20_14_the_kind_chips_and_their_words", () => {
  assert.deepEqual(
    KINDS.map((kind) => kind.label),
    ["All", "Chat", "Image", "Video", "Speech to text", "Text to speech", "Embedding", "Classify"],
  );
  assert.equal(kindWord("chat"), "Chat");
  assert.equal(kindWord("transcription"), "Speech to text");
  assert.equal(kindWord("speech"), "Text to speech");
  assert.equal(kindWord("classifier"), "Classify");
  assert.equal(kindWord("embedding"), "Embedding");
  assert.equal(kindWord("image"), "Image");
  assert.equal(kindWord("video"), "Video");
  assert.equal(kindWord("hologram"), "hologram", "a kind the page doesn't know shows as written");
});

test("s20_19_s20_14_each_kind_chip_counts_what_has_a_model_of_that_kind", () => {
  // Providers (each a list of its models' kinds) or models (one kind each).
  assert.deepEqual(kindCounts([["chat", "embedding", "chat"], ["chat"], ["speech"], []]), {
    all: 4,
    chat: 2,
    image: 0,
    video: 0,
    transcription: 0,
    speech: 1,
    embedding: 1,
    classifier: 0,
  });
});

test("s20_19_tier_words_and_live_or_stale", () => {
  assert.equal(tierWord("prime"), "Prime");
  assert.equal(tierWord("subprime"), "Subprime");
  assert.equal(tierWord("niche"), "Niche");
  assert.equal(tierWord("aggregator"), "Aggregator");
  assert.equal(tierWord("mystery"), "mystery");
  assert.equal(liveWord("stale"), "stale");
  for (const status of ["ok", "", "error", "STALE"]) {
    assert.equal(liveWord(status), "live", "only `stale` reads stale (decision 457)");
  }
  assert.equal(STALE_NOTE, "Catalog is stale. Models will populate once this provider is refreshed.");
});

test("s20_19_context_as_k_or_m_ctx", () => {
  assert.equal(contextLabel(128_000), "128K ctx");
  assert.equal(contextLabel(131_072), "131K ctx");
  assert.equal(contextLabel(32_768), "33K ctx");
  assert.equal(contextLabel(1_000_000), "1M ctx");
  assert.equal(contextLabel(1_048_576), "1M ctx");
  assert.equal(contextLabel(2_000_000), "2M ctx");
  assert.equal(contextLabel(1_500_000), "1.5M ctx");
  assert.equal(contextLabel(999_999), "1M ctx");
  assert.equal(contextLabel(512), "512 ctx");
  assert.equal(contextLabel(null), "");
});

test("s20_19_sheet_generated_as_date_time_and_utc", () => {
  assert.equal(generatedLabel("2026-11-24T06:00:00Z"), "Sheet generated 2026-11-24 06:00 UTC");
  assert.equal(generatedLabel("2026-11-24T07:05:59+01:00"), "Sheet generated 2026-11-24 06:05 UTC");
  assert.equal(generatedLabel("yesterday"), "Sheet generated yesterday");
  assert.equal(generatedLabel(null), null);
});

test("s20_19_counts_chips_and_labels", () => {
  assert.equal(modelCount(0), "no models");
  assert.equal(modelCount(1), "1 model");
  assert.equal(modelCount(12), "12 models");
  assert.equal(snapshotsLabel(1), "+1 snapshot");
  assert.equal(snapshotsLabel(3), "+3 snapshots");
  assert.equal(addSelectedLabel(2, 9), "＋ Add selected (2 of 9)");
  assert.equal(ALL_FAMILIES, "All families");
  assert.deepEqual(abilities({ images: true, pdf: true, audio: true, tools: true, thinking: true }), [
    "Vision",
    "Docs",
    "Audio",
    "Tools",
    "Thinking",
  ]);
  assert.deepEqual(abilities({ images: false, pdf: false, audio: false, tools: true, thinking: false }), ["Tools"]);
});
