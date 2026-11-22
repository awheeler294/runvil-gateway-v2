// Reading the llama.cpp routes' answers (read.ts, S-20.31): the shapes of
// docs/openapi.json (S-13.24, S-13.26, S-13.28, S-13.31), a bad field read
// as empty, release-note links kept only when they go to GitHub (S-13.30),
// and a refusal's code and message (C-11.1). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { IDLE, readBuilds, readJob, readNotes, readRefusal, readUpdate } from "./read.ts";

const JOB = {
  state: "running",
  operation: "update",
  requested_backend: null,
  message: "downloading llama.cpp b12620 (vulkan)",
  from_tag: "b12503",
  to_tag: "b12620",
  reload_required: null,
  error: null,
  progress: 0.42,
  phase: "downloading",
  started_at: "2026-11-22T08:00:00Z",
  finished_at: null,
};

test("s20_31_the_job_reads_its_state_operation_message_and_progress", () => {
  assert.deepEqual(readJob(JOB), {
    state: "running",
    operation: "update",
    message: "downloading llama.cpp b12620 (vulkan)",
    toTag: "b12620",
    reloadRequired: false,
    error: null,
    progress: 0.42,
  });
  assert.deepEqual(readJob({ ...JOB, state: "odd", operation: "other", progress: 3 }), { ...readJob(JOB), state: "idle", operation: null, progress: 1 });
  for (const bad of [undefined, null, 3, "x", []]) {
    assert.deepEqual(readJob(bad), IDLE, JSON.stringify(bad));
  }
});

test("s20_31_the_update_answer_gives_the_release_build_age_size_and_job", () => {
  const answer = {
    supported: true,
    reason: null,
    source: "own",
    release_repo: "ggml-org/llama.cpp",
    installed_tag: "b12503",
    installed_at: "2026-11-10T08:28:45Z",
    backend: "vulkan",
    latest_tag: "b12620",
    update_available: true,
    stale: true,
    age_days: 12,
    update_size_bytes: 41_234_567,
    error: null,
    job: JOB,
  };
  assert.deepEqual(readUpdate(answer), {
    source: "own",
    reason: null,
    installedTag: "b12503",
    backend: "vulkan",
    latestTag: "b12620",
    updateAvailable: true,
    ageDays: 12,
    updateSize: 41_234_567,
    error: null,
    job: readJob(JOB),
  });
  const odd = readUpdate({ source: 5, update_available: "yes", age_days: -1, update_size_bytes: "big" });
  assert.equal(odd?.source, "none");
  assert.equal(odd?.updateAvailable, false);
  assert.equal(odd?.ageDays, null);
  assert.equal(odd?.updateSize, null);
  assert.deepEqual(odd?.job, IDLE);
  assert.equal(readUpdate([]), undefined);
  assert.equal(readUpdate(null), undefined);
});

test("s20_31_the_builds_answer_gives_one_row_per_build_in_its_order", () => {
  const builds = readBuilds({
    supported: true,
    source: "own",
    backend: "vulkan",
    automatic: "vulkan",
    installed_tag: "b12503",
    options: [
      { backend: "cpu", available: true, unavailable_reason: null, release_tag: "b12620", asset: "a.zip", download_size_bytes: 38_000_000 },
      { backend: "rocm", available: false, unavailable_reason: "no AMD card", release_tag: "b12620", asset: null, download_size_bytes: null },
      { available: true },
    ],
    error: null,
    job: JOB,
  });
  assert.deepEqual(builds, {
    source: "own",
    backend: "vulkan",
    automatic: "vulkan",
    options: [
      { backend: "cpu", available: true, reason: null, tag: "b12620", asset: "a.zip", size: 38_000_000 },
      { backend: "rocm", available: false, reason: "no AMD card", tag: "b12620", asset: null, size: null },
    ],
    error: null,
    job: readJob(JOB),
  });
  assert.deepEqual(readBuilds({ options: "none" })?.options, []);
  assert.equal(readBuilds(7), undefined);
});

test("s20_31_s13_30_release_notes_keep_links_only_to_github", () => {
  const notes = readNotes({
    matched: true,
    installed_tag: "b12503",
    latest_tag: "b12620",
    changes: [
      {
        summary: "server: <script>alert(1)</script> fix",
        links: [
          { label: "b12620", url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620" },
          { label: "elsewhere", url: "https://example.com/x" },
          { label: "sneaky", url: "https://github.com.example.com/x" },
          { label: "script", url: "javascript:alert(1)" },
        ],
      },
      { links: [] },
    ],
    total_changes: 64,
    truncated: true,
    release_url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620",
    error: null,
  });
  assert.deepEqual(notes, {
    matched: true,
    changes: [
      {
        summary: "server: <script>alert(1)</script> fix",
        links: [
          { label: "b12620", url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620" },
          { label: "elsewhere", url: null },
          { label: "sneaky", url: null },
          { label: "script", url: null },
        ],
      },
    ],
    total: 64,
    truncated: true,
    releaseUrl: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620",
    error: null,
  });
  assert.equal(readNotes({ release_url: "http://github.com/x" })?.releaseUrl, null);
  assert.equal(readNotes("x"), undefined);
});

test("s20_31_s20_6_a_refusal_gives_its_code_and_message", () => {
  const refusal = { error: { message: "2 request(s) are being answered", type: "invalid_request_error", code: "model_busy" } };
  assert.deepEqual(readRefusal(refusal), { code: "model_busy", message: "2 request(s) are being answered" });
  assert.deepEqual(readRefusal({ error: { message: "no code" } }), { code: "", message: "no code" });
  for (const bad of [undefined, {}, { error: "x" }, { error: { code: "x" } }]) {
    assert.equal(readRefusal(bad), undefined, JSON.stringify(bad));
  }
});
