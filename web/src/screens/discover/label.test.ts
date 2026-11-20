// The quant labels the page reads from file names (label.ts, S-9.14) and
// which files count as model files (S-17.16, S-15.29): the "Fits my
// machine" filter adds up each label's files to find a repo's smallest
// version (S-20.17). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { fileLabel, isModelFile } from "./label.ts";

test("s20_17_s9_14_labels_are_read_from_file_names_as_the_gateway_reads_them", () => {
  const cases: [string, string][] = [
    ["Qwen3-4B-Q4_K_M.gguf", "Q4_K_M"],
    ["qwen3-4b-q8_0.gguf", "q8_0"],
    ["Model-UD-Q4_K_XL.gguf", "UD-Q4_K_XL"],
    ["Model-IQ4_XS.gguf", "IQ4_XS"],
    ["Model-TQ1_0.gguf", "TQ1_0"],
    ["Model-Q6_K.gguf", "Q6_K"],
    ["Model-BF16.gguf", "BF16"],
    ["Model-F16-Q4_K_M.gguf", "Q4_K_M"],
    ["Model-MXFP4.gguf", "MXFP4"],
    ["Model-Q3_K_M-3.53bpw.gguf", "Q3_K_M-3.53bpw"],
    ["Q4_K_M/Big-Q4_K_M-00001-of-00002.gguf", "Q4_K_M"],
    ["BF16/Big-00001-of-00003.gguf", "BF16"],
    ["Model-weird.gguf", "weird"],
    ["plain.gguf", "plain"],
  ];
  for (const [path, label] of cases) {
    assert.equal(fileLabel(path), label, path);
  }
});

test("s20_17_s17_16_projectors_calibration_and_helper_files_are_not_model_files", () => {
  assert.equal(isModelFile("Qwen3-4B-Q4_K_M.gguf"), true);
  assert.equal(isModelFile("sub/Qwen3-4B-Q4_K_M.GGUF"), true);
  for (const path of [
    "README.md",
    "mmproj-F16.gguf",
    "sub/Model-MMPROJ-bf16.gguf",
    "imatrix.gguf",
    "imatrix_unsloth.gguf",
    "mtp-Q8_0.gguf",
    "mtp/Model-Q8_0.gguf",
    "Model-dspark-Q4_K_M.gguf",
    "a//b.gguf",
    "../x.gguf",
    "a\\b.gguf",
    ".gguf/x",
  ]) {
    assert.equal(isModelFile(path), false, path);
  }
});
