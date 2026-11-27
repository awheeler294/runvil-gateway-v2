// What the Model folders screen shows (view.ts; S-20.41, S-19.18,
// decisions 524 and 529, the approved sketch sketches/model-folders-v2.html):
// the staged (or saved) folders matched with the folders in effect for
// their status and count, "Not applied yet" and "—" otherwise; `--scan-dir`
// folders "For this run only", never removable; the statuses in plain
// words; the suggested chips without the folders listed. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { NOT_APPLIED, NO_SUGGESTIONS, RUN_ONLY, type ScanFolders, foldersView, modelsText, statusView } from "./view.ts";

const SAVED: ScanFolders = {
  known: true,
  entries: ["D:\\Models", { path: "E:\\More models", subfolders: true }],
  folders: [
    { path: "D:\\Models", subfolders: false, source: "file", status: "ok", models: 7 },
    { path: "E:\\More models", subfolders: true, source: "file", status: "missing", models: 0 },
    { path: "C:\\Users\\me\\Downloads\\gguf", subfolders: false, source: "command_line", status: "ok", models: 1 },
  ],
};

test("s20_41_rows_matched_with_folders_in_effect", () => {
  const view = foldersView(SAVED, null, [], false);
  assert.equal(view.known, true);
  assert.deepEqual(
    view.rows.map((row) => [row.path, row.status?.label ?? null, row.count, row.subfolders, row.index]),
    [
      ["D:\\Models", "OK", "7 models", false, 0],
      ["E:\\More models", "Missing", "0 models", true, 1],
      ["C:\\Users\\me\\Downloads\\gguf", "OK", "1 model", false, null],
    ],
  );
  // Letter case and spaces ignored for a Windows path.
  const staged = foldersView(SAVED, [" d:\\models "], [], false);
  assert.equal(staged.rows[0]?.status?.label, "OK");
  assert.equal(staged.rows[0]?.path, " d:\\models ", "shown as written");
  // "include subfolders" changed: the status stays until Apply.
  const changed = foldersView(SAVED, [{ path: "D:\\Models", subfolders: true }], [], false);
  assert.deepEqual([changed.rows[0]?.status?.label, changed.rows[0]?.subfolders], ["OK", true]);
  assert.equal(foldersView({ known: false, entries: [], folders: [] }, null, null, false).known, false);
});

test("s20_41_not_applied_yet_for_a_staged_folder", () => {
  const view = foldersView(SAVED, ["D:\\Models", "F:\\New"], [], false);
  assert.deepEqual(
    view.rows.map((row) => [row.path, row.status, row.count]),
    [
      ["D:\\Models", { label: "OK", tone: "good" }, "7 models"],
      ["F:\\New", null, "—"],
      ["C:\\Users\\me\\Downloads\\gguf", { label: "OK", tone: "good" }, "1 model"],
    ],
    "a removed folder leaves the list; a new one is not applied yet",
  );
  assert.equal(NOT_APPLIED, "Not applied yet");
});

test("s20_41_scan_dir_rows_cannot_be_removed", () => {
  const rows = foldersView(SAVED, null, [], false).rows;
  assert.deepEqual(
    rows.map((row) => [row.runOnly, row.index]),
    [
      [false, 0],
      [false, 1],
      [true, null],
    ],
  );
  assert.equal(RUN_ONLY, "For this run only (--scan-dir)");
  // Entries that are not folders are left out, their places kept.
  const odd = foldersView({ ...SAVED, entries: [3, "D:\\Models"] }, null, [], false).rows;
  assert.deepEqual(
    odd.map((row) => row.index),
    [1, null],
  );
  assert.equal(new Set(odd.map((row) => row.key)).size, odd.length, "each row has its own key");
});

test("s20_41_statuses_in_plain_words", () => {
  assert.deepEqual(statusView("ok"), { label: "OK", tone: "good" });
  assert.deepEqual(statusView("missing"), { label: "Missing", tone: "bad" });
  assert.deepEqual(statusView("permission_denied"), { label: "No permission", tone: "bad" });
  assert.deepEqual(statusView("unreadable"), { label: "Unreadable", tone: "bad" });
  assert.deepEqual(statusView("partial"), { label: "Partly read", tone: "warn" });
  assert.deepEqual(statusView("asleep"), { label: "asleep", tone: "plain" }, "a word the page doesn't know, as the Gateway gives it");
  assert.deepEqual(statusView(""), { label: "—", tone: "plain" });
  assert.equal(modelsText(0), "0 models");
  assert.equal(modelsText(1), "1 model");
  assert.equal(modelsText(200), "200 models");
});

test("s20_41_slow_pill", () => {
  // S-19.41: a folder not looked at within 5 seconds reads "Slow" in an amber pill (decision 529).
  assert.deepEqual(statusView("slow"), { label: "Slow", tone: "warn" });
  const view = foldersView(
    { known: true, entries: ["N:\\Share"], folders: [{ path: "N:\\Share", subfolders: false, source: "file", status: "slow", models: 3 }] },
    null,
    null,
    false,
  );
  assert.deepEqual(
    view.rows.map((row) => [row.status, row.count]),
    [[{ label: "Slow", tone: "warn" }, "3 models"]],
    "its models from the last look are still counted",
  );
});

test("s20_41_chips_leave_out_listed_folders", () => {
  const suggested = ["c:\\users\\me\\downloads\\GGUF", "C:\\Users\\me\\.lmstudio\\models", "D:\\Models"];
  assert.deepEqual(foldersView(SAVED, null, suggested, false).chips, ["C:\\Users\\me\\.lmstudio\\models"]);
  assert.equal(foldersView(SAVED, null, suggested, false).noSuggestions, false);
  const none = foldersView(SAVED, null, ["D:\\Models"], false);
  assert.deepEqual([none.chips, none.noSuggestions], [[], true]);
  assert.equal(NO_SUGGESTIONS, "No suggestions.");
  const unknown = foldersView(SAVED, null, null, false);
  assert.deepEqual([unknown.chips, unknown.noSuggestions], [[], false], "nothing said before the answer");
  // A staged folder counts as listed.
  assert.deepEqual(foldersView(SAVED, ["C:\\Users\\me\\.lmstudio\\models"], suggested, true).chips, ["D:\\Models"]);
  assert.equal(foldersView(SAVED, null, [], true).busy, true);
});
