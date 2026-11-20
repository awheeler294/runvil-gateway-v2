// Discover's search rules (search.ts, S-20.15): a pasted link or `owner/name`
// opens that repo, anything else is searched; the search calls with the
// sort and one call per ticked type chip, merged a repo once; the results
// are read without ever crashing on a bad field and shown as text; the
// list's head. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  CHIPS,
  avatarUrl,
  pictureSource,
  SORTS,
  chipsAfter,
  compact,
  dateText,
  downloadedRepos,
  headText,
  mergeResults,
  parseInput,
  readResult,
  searchPaths,
} from "./search.ts";

test("s20_15_a_pasted_link_or_owner_name_opens_that_repo", () => {
  assert.deepEqual(parseInput("https://huggingface.co/Qwen/Qwen3-4B-GGUF"), { kind: "repo", owner: "Qwen", name: "Qwen3-4B-GGUF" });
  assert.deepEqual(parseInput("  https://hf.co/unsloth/gemma-3-GGUF/tree/main  "), { kind: "repo", owner: "unsloth", name: "gemma-3-GGUF" });
  assert.deepEqual(parseInput("https://huggingface.co/models/Qwen/Qwen3-4B?x=1"), { kind: "repo", owner: "Qwen", name: "Qwen3-4B" });
  assert.deepEqual(parseInput("HTTPS://HuggingFace.co/spaces/a/b"), { kind: "repo", owner: "a", name: "b" });
  assert.deepEqual(parseInput("Qwen/Qwen3-4B-GGUF"), { kind: "repo", owner: "Qwen", name: "Qwen3-4B-GGUF" });
  assert.deepEqual(parseInput("bartowski/Llama_3.2-1B"), { kind: "repo", owner: "bartowski", name: "Llama_3.2-1B" });
  // Other links and text are searched as words.
  assert.deepEqual(parseInput("https://huggingface.co/models"), { kind: "words", q: "models" });
  assert.deepEqual(parseInput("https://huggingface.co/Qwen"), { kind: "words", q: "Qwen" });
  assert.deepEqual(parseInput("https://example.com/Qwen/x"), { kind: "words", q: "https://example.com/Qwen/x" });
  assert.deepEqual(parseInput(" qwen3 coder "), { kind: "words", q: "qwen3 coder" });
  assert.deepEqual(parseInput("a/b/c"), { kind: "words", q: "a/b/c" });
  assert.deepEqual(parseInput("a b/c"), { kind: "words", q: "a b/c" });
  assert.deepEqual(parseInput(""), { kind: "words", q: "" });
});

test("s20_15_the_sorts_and_type_chips_are_the_specs", () => {
  assert.deepEqual(
    SORTS.map((sort) => [sort.label, sort.value]),
    [
      ["Most downloads", "downloads"],
      ["Trending", "trendingScore"],
      ["Newest", "lastModified"],
    ],
  );
  assert.deepEqual(
    CHIPS.map((chip) => [chip.label, chip.tags]),
    [
      ["Chat", ["text-generation"]],
      ["Embedding", ["feature-extraction", "sentence-similarity"]],
      ["Reranker", ["text-classification"]],
      ["STT", ["automatic-speech-recognition"]],
      ["Image", ["text-to-image"]],
      ["TTS", ["text-to-speech"]],
    ],
  );
  // "All" unticks the others; a chip toggles; none ticked is All.
  assert.deepEqual(chipsAfter(["Chat"], "Embedding"), ["Chat", "Embedding"]);
  assert.deepEqual(chipsAfter(["Chat", "Embedding"], "Chat"), ["Embedding"]);
  assert.deepEqual(chipsAfter(["Chat", "STT"], "All"), []);
});

test("s20_15_one_search_per_ticked_chip_tag_with_the_specs_fields", () => {
  const base = "/admin/hf/search?filter=gguf&sort=downloads&direction=-1&limit=100&full=true";
  assert.deepEqual(searchPaths("", "downloads", []), [base]);
  assert.deepEqual(searchPaths("qwen 3&x=1", "trendingScore", []), [
    "/admin/hf/search?q=qwen+3%26x%3D1&filter=gguf&sort=trendingScore&direction=-1&limit=100&full=true",
  ]);
  assert.deepEqual(searchPaths("", "lastModified", ["Embedding", "STT"]), [
    "/admin/hf/search?filter=gguf&sort=lastModified&direction=-1&limit=100&full=true&pipeline_tag=feature-extraction",
    "/admin/hf/search?filter=gguf&sort=lastModified&direction=-1&limit=100&full=true&pipeline_tag=sentence-similarity",
    "/admin/hf/search?filter=gguf&sort=lastModified&direction=-1&limit=100&full=true&pipeline_tag=automatic-speech-recognition",
  ]);
});

test("s20_15_results_are_read_without_crashing_and_merged_a_repo_once", () => {
  const qwen = { id: "Qwen/Qwen3-4B-GGUF", likes: 12, downloads: 1_234_567, lastModified: "2026-05-01T10:00:00.000Z" };
  assert.deepEqual(readResult(qwen), {
    id: "Qwen/Qwen3-4B-GGUF",
    owner: "Qwen",
    name: "Qwen3-4B-GGUF",
    likes: 12,
    downloads: 1_234_567,
    updated: "2026-05-01",
  });
  assert.deepEqual(readResult({ modelId: "a/b", likes: "x", downloads: -1, lastModified: "nonsense" }), {
    id: "a/b",
    owner: "a",
    name: "b",
    likes: null,
    downloads: null,
    updated: null,
  });
  for (const bad of [null, 3, "x", [], {}, { id: 4 }, { id: "" }, { id: "no-slash" }, { id: "a/" }, { id: "/b" }, { id: "a/b/c" }]) {
    assert.equal(readResult(bad), undefined, JSON.stringify(bad));
  }
  const merged = mergeResults([[qwen, { id: "a/b" }, null], "not a list", [{ id: "A/B" }, { id: "c/d" }, qwen]]);
  assert.deepEqual(
    merged.map((one) => one.id),
    ["Qwen/Qwen3-4B-GGUF", "a/b", "c/d"],
  );
});

test("s20_15_numbers_and_dates_as_the_design_shows_them", () => {
  assert.equal(compact(999), "999");
  assert.equal(compact(1_234), "1.2K");
  assert.equal(compact(1_234_567), "1.2M");
  assert.equal(compact(null), null);
  assert.equal(dateText("2026-05-01T10:00:00.000Z"), "2026-05-01");
  assert.equal(dateText(""), null);
  assert.equal(dateText(5), null);
});

test("s20_15_a_result_is_downloaded_when_a_downloaded_library_row_is_a_version_of_it", () => {
  const set = downloadedRepos([
    { repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M", downloaded: true },
    { repo: "a/b:Q8_0", downloaded: false },
    { repo: null, downloaded: true },
  ]);
  assert.equal(set.has("qwen/qwen3-4b-gguf"), true);
  assert.equal(set.has("a/b"), false);
});

test("s20_15_s20_17_the_lists_head", () => {
  assert.equal(headText({ searching: true, count: 0, capped: false, fit: null }), "Searching Hugging Face…");
  assert.equal(headText({ searching: false, count: 1, capped: false, fit: null }), "1 result");
  assert.equal(headText({ searching: false, count: 7, capped: false, fit: null }), "7 results");
  assert.equal(headText({ searching: false, count: 100, capped: true, fit: null }), "Top 100 results");
  assert.equal(headText({ searching: false, count: 9, capped: false, fit: { shown: 4, checking: true } }), "Checking sizes… 4 of 9 so far");
  assert.equal(headText({ searching: false, count: 9, capped: false, fit: { shown: 4, checking: false } }), "4 of 9 fit this machine");
});

test("s20_29_publishers_pictures_come_only_from_hugging_faces_avatars", () => {
  assert.equal(avatarUrl("Qwen"), "https://huggingface.co/api/avatars/Qwen");
  assert.equal(avatarUrl("a\"><img src=x>"), "https://huggingface.co/api/avatars/a%22%3E%3Cimg%20src%3Dx%3E");
  assert.equal(avatarUrl("../../evil"), "https://huggingface.co/api/avatars/..%2F..%2Fevil");
  assert.equal(new URL(avatarUrl("?x#y")).origin, "https://huggingface.co");
});

test("s20_15_s20_29_a_name_with_markup_is_read_as_text_and_dot_names_are_refused", () => {
  const markup = "<img src=x onerror=alert(1)>";
  assert.deepEqual(readResult({ id: `evil/${markup}` }), {
    id: `evil/${markup}`,
    owner: "evil",
    name: markup,
    likes: null,
    downloads: null,
    updated: null,
  });
  for (const id of ["./b", "../b", "a/.", "a/..", ".../b", "a/..."]) {
    assert.equal(readResult({ id }), undefined, id);
  }
  for (const text of ["../x", "a/..", "./b", "https://huggingface.co/../x", "https://hf.co/a/.."]) {
    assert.equal(parseInput(text).kind, "words", text);
  }
  assert.deepEqual(parseInput("a.b/.c"), { kind: "repo", owner: "a.b", name: ".c" });
});

test("s20_29_a_publishers_picture_that_failed_is_not_asked_again", () => {
  const failed = new Set(["gone"]);
  assert.equal(pictureSource("Qwen", failed), "https://huggingface.co/api/avatars/Qwen");
  assert.equal(pictureSource("gone", failed), "icons/runvil-icon.png");
});
