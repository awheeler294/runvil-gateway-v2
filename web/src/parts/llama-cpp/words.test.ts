// The llama.cpp section's words (words.ts, S-20.31), as the owner's
// approved sketch (sketches/llama-cpp.html) has them: the builds' names,
// sizes, the age, the questions and what the page says when a job ends.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { ageText, buildLabel, isLarge, jobTitle, largeQuestion, outcome, sizeText } from "./words.ts";

const DONE = { state: "success", operation: "update", message: "Updated llama.cpp from b1 to b2 (vulkan). Reload your model to use it.", toTag: "b2", reloadRequired: true, error: null, progress: 1 } as const;

test("s20_31_builds_sizes_and_age_read_as_the_sketch_has_them", () => {
  assert.equal(buildLabel("auto"), "Automatic (recommended)");
  assert.equal(buildLabel("cpu"), "Processor only");
  assert.equal(buildLabel("cuda"), "NVIDIA (CUDA)");
  // The CUDA version, when the build's file name gives one (the sketch's "NVIDIA (CUDA 12.4)").
  assert.equal(buildLabel("cuda", "llama-b12620-bin-win-cuda-12.4-x64.zip"), "NVIDIA (CUDA 12.4)");
  assert.equal(buildLabel("cuda", "cudart-llama-bin-win-cuda-13.1-x64.zip"), "NVIDIA (CUDA 13.1)");
  assert.equal(buildLabel("cuda", "llama-b12620-bin-win-cuda-x64.zip"), "NVIDIA (CUDA)");
  assert.equal(buildLabel("cuda", null), "NVIDIA (CUDA)");
  assert.equal(buildLabel("vulkan", "llama-b12620-bin-win-cuda-12.4-x64.zip"), "Vulkan (any graphics card)");
  assert.equal(buildLabel("rocm"), "AMD (ROCm)");
  assert.equal(buildLabel("vulkan"), "Vulkan (any graphics card)");
  assert.equal(buildLabel("metal"), "Apple (Metal)");
  assert.equal(buildLabel("other"), "other");
  assert.equal(sizeText(41_234_567), "41 MB");
  assert.equal(sizeText(1_310_000_000), "1.31 GB");
  assert.equal(sizeText(400_000), "0.4 MB");
  assert.equal(ageText(null), null);
  assert.equal(ageText(0), "installed today");
  assert.equal(ageText(1), "installed 1 day ago");
  assert.equal(ageText(12), "installed 12 days ago");
});

test("s20_31_s13_10_a_build_over_1_gb_asks_first", () => {
  assert.equal(isLarge(1_000_000_000), false);
  assert.equal(isLarge(1_000_000_001), true);
  assert.equal(isLarge(null), false);
  assert.equal(largeQuestion(1_310_000_000), "This build is a large download (1.31 GB). Download it?");
});

test("s20_31_the_end_of_a_job_says_to_load_models_again_when_needed", () => {
  assert.equal(jobTitle("install"), "Installing llama.cpp");
  assert.equal(jobTitle("update"), "Updating llama.cpp");
  assert.equal(jobTitle("switch"), "Switching llama.cpp");
  assert.equal(jobTitle(null), "llama.cpp");
  assert.deepEqual(outcome(DONE), { kind: "ok", lines: ["llama.cpp b2 is in place. Load your models again to use it."] });
  // The sketch's words for an install, whatever the job's own message.
  assert.deepEqual(outcome({ ...DONE, operation: "install", reloadRequired: false, message: "Installed llama.cpp b2 (vulkan)." }), {
    kind: "ok",
    lines: ["llama.cpp b2 is installed."],
  });
  assert.deepEqual(outcome({ ...DONE, operation: "install", reloadRequired: false, message: null }), { kind: "ok", lines: ["llama.cpp b2 is installed."] });
  // An install while a model ran from PATH: load again (S-20.31, S-13.42's reload_required).
  assert.deepEqual(outcome({ ...DONE, operation: "install" }), { kind: "ok", lines: ["llama.cpp b2 is in place. Load your models again to use it."] });
  assert.deepEqual(outcome({ ...DONE, operation: "switch", reloadRequired: false }), { kind: "ok", lines: ["llama.cpp b2 is in place."] });
  assert.deepEqual(outcome({ ...DONE, operation: "switch", reloadRequired: false, toTag: null }), { kind: "ok", lines: ["llama.cpp is in place."] });
  assert.deepEqual(
    outcome({ ...DONE, state: "error", message: "The update failed; the installed build was kept.", error: "checksum mismatch", reloadRequired: false }),
    { kind: "error", lines: ["The update failed; the installed build was kept.", "checksum mismatch"] },
  );
  assert.deepEqual(outcome({ ...DONE, state: "error", message: null, error: null }), { kind: "error", lines: ["The llama.cpp job failed."] });
});
