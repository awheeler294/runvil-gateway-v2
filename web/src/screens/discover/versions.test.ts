// A repo's version table (versions.ts, S-20.16, S-20.18): the versions read
// from `/versions` without crashing, smallest first; each row's quant,
// "Recommended", "<n> parts", size, fit badge and action; "Too large"
// rows hidden with "Fits my machine". Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { actionFor, partsText, readVersions, sizeText, tableView } from "./versions.ts";

const GB = 1e9;
const GIB = 1024 ** 3;
const ARC = { card: { free: 8 * GB, total: 9 * GB }, ramFree: 12 * GB };

const version = (quant: string, sizeBytes: number, more: Record<string, unknown> = {}) => ({
  file: `M-${quant}.gguf`,
  quant,
  size_bytes: sizeBytes,
  download_bytes: sizeBytes,
  downloaded: false,
  ...more,
});

test("s20_16_versions_are_read_smallest_first_without_crashing", () => {
  const read = readVersions({
    repo: "a/b",
    versions: [version("Q8_0", 8 * GB), version("Q4_K_M", 4 * GB, { downloaded: true }), null, { quant: 3 }, version("Q2_K", -1), version("Q6_K", 4 * GB)],
  });
  assert.deepEqual(read, [
    { file: "M-Q4_K_M.gguf", quant: "Q4_K_M", sizeBytes: 4 * GB, downloadBytes: 4 * GB, downloaded: true },
    { file: "M-Q6_K.gguf", quant: "Q6_K", sizeBytes: 4 * GB, downloadBytes: 4 * GB, downloaded: false },
    { file: "M-Q8_0.gguf", quant: "Q8_0", sizeBytes: 8 * GB, downloadBytes: 8 * GB, downloaded: false },
  ]);
  assert.deepEqual(readVersions({ versions: [] }), []);
  for (const bad of [undefined, null, [], {}, { versions: "x" }]) {
    assert.equal(readVersions(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_16_sizes_in_mib_below_1_gib_else_gib_and_parts_from_the_file_name", () => {
  assert.equal(sizeText(500 * 1024 ** 2), "500 MiB");
  assert.equal(sizeText(GIB - 1), "1024 MiB");
  assert.equal(sizeText(GIB), "1.0 GiB");
  assert.equal(sizeText(2.54 * GIB), "2.5 GiB");
  assert.equal(partsText("Q4_K_M/Big-Q4_K_M-00001-of-00003.gguf"), "3 parts");
  assert.equal(partsText("Big-Q4_K_M-00001-OF-00012.GGUF"), "12 parts");
  assert.equal(partsText("Big-Q4_K_M-00002-of-00003.gguf"), null);
  assert.equal(partsText("Big-Q4_K_M-00001-of-00001.gguf"), null);
  assert.equal(partsText("Big-Q4_K_M.gguf"), null);
});

test("s20_16_s20_18_each_rows_action", () => {
  const v = { file: "f", quant: "Q4_K_M", sizeBytes: 4 * GB, downloadBytes: 5 * GB, downloaded: false };
  const running = { id: 3, source: "a/b:Q4_K_M", status: "running", error: null, fraction: 0.426, model: null, startedBy: "download" };
  assert.deepEqual(actionFor(v, running, false, GB), { kind: "progress", percent: 42, cancel: 3, cancelling: false });
  assert.deepEqual(actionFor({ ...v, downloaded: true }, { ...running, id: null, startedBy: "load" }, false, GB), {
    kind: "progress",
    percent: 42,
    cancel: null,
    cancelling: false,
  });
  assert.deepEqual(actionFor({ ...v, downloaded: true }, undefined, false, GB), { kind: "downloaded" });
  assert.deepEqual(actionFor(v, undefined, false, 4.9 * GB), { kind: "no-disk" }, "download_bytes against the free space");
  assert.deepEqual(actionFor(v, undefined, false, 5 * GB), { kind: "download", busy: false });
  assert.deepEqual(actionFor(v, undefined, false, undefined), { kind: "download", busy: false }, "never on a guess");
  assert.deepEqual(actionFor(v, undefined, true, undefined), { kind: "download", busy: true });
});

test("s20_16_s20_17_the_table_with_recommended_and_too_large_rows_hidden", () => {
  const versions = readVersions({
    versions: [
      version("Q2_K", 2 * GB),
      version("Q4_K_M", 6 * GB, { file: "Q4/M-Q4_K_M-00001-of-00002.gguf" }),
      version("Q8_0", 8 * GB),
      version("F16", 16 * GB),
    ],
  }) ?? [];
  const jobs = [{ id: 1, source: "A/B:q8_0", status: "running", error: null, fraction: 0.5, model: null, startedBy: "download" }];
  const all = tableView("a/b", versions, { memory: ARC, fitsOnly: false, jobs, starting: [], cancelling: [], diskFree: 100 * GB });
  assert.equal(all.hidden, 0);
  assert.deepEqual(
    all.rows.map((row) => [row.quant, row.recommended, row.parts, row.size, row.fit?.label, row.action.kind]),
    [
      ["Q2_K", false, null, "1.9 GiB", "Fits GPU", "download"],
      ["Q4_K_M", true, "2 parts", "5.6 GiB", "Fits GPU", "download"],
      ["Q8_0", false, null, "7.5 GiB", "CPU only", "progress"],
      ["F16", false, null, "14.9 GiB", "Too large", "download"],
    ],
  );
  assert.equal(all.rows[1]?.source, "a/b:Q4_K_M");
  const fits = tableView("a/b", versions, { memory: ARC, fitsOnly: true, jobs: [], starting: ["a/b:q2_k"], cancelling: [], diskFree: undefined });
  assert.equal(fits.hidden, 1);
  assert.deepEqual(
    fits.rows.map((row) => row.quant),
    ["Q2_K", "Q4_K_M", "Q8_0"],
  );
  assert.deepEqual(fits.rows[0]?.action, { kind: "download", busy: true });
});

test("s20_18_the_cancel_of_a_download_being_cancelled_cannot_be_pressed", () => {
  const v = { file: "f", quant: "Q4_K_M", sizeBytes: GB, downloadBytes: GB, downloaded: false };
  const running = { id: 3, source: "a/b:Q4_K_M", status: "running", error: null, fraction: 0.5, model: null, startedBy: "download" };
  assert.deepEqual(actionFor(v, running, false, GB, true), { kind: "progress", percent: 50, cancel: 3, cancelling: true });
  const table = tableView("a/b", [v], { memory: ARC, fitsOnly: false, jobs: [running], starting: [], cancelling: [3], diskFree: GB });
  assert.deepEqual(table.rows[0]?.action, { kind: "progress", percent: 50, cancel: 3, cancelling: true });
});
