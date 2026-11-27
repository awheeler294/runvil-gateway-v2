// The changes the Model folders screen makes to `local.scan_dirs`
// (edits.ts; S-20.41, S-19.16, decisions 524 and 525): adding a folder as
// plain text, once (letter case ignored for a Windows path); removing one;
// "include subfolders" written as `{ path, subfolders = true }` and back to
// plain text; every other folder and every other setting left as written.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { SCAN_DIRS, edited, entryPath, entrySubfolders, sameFolder, scanDirsChange } from "./edits.ts";

const LIST: readonly unknown[] = ["D:\\Models", { path: "E:\\More models", subfolders: true }, 7, "  /home/me/models  "];

test("s20_41_an_entry_is_read_as_its_path_and_subfolders", () => {
  assert.equal(entryPath("D:\\Models"), "D:\\Models");
  assert.equal(entryPath({ path: "E:\\x", subfolders: true }), "E:\\x");
  for (const none of [7, null, {}, { path: 3 }]) {
    assert.equal(entryPath(none), null, JSON.stringify(none));
  }
  assert.equal(entrySubfolders({ path: "E:\\x", subfolders: true }), true);
  assert.equal(entrySubfolders({ path: "E:\\x" }), false);
  assert.equal(entrySubfolders("E:\\x"), false);
});

test("s20_41_s19_16_the_same_folder_ignores_spaces_and_windows_letter_case", () => {
  assert.equal(sameFolder(" D:\\Models ", "d:\\models"), true);
  assert.equal(sameFolder("C:/Models", "c:/models"), true);
  assert.equal(sameFolder("/home/Me", "/home/me"), false, "letter case counts outside Windows paths");
  assert.equal(sameFolder("/home/me", " /home/me"), true);
  assert.equal(sameFolder("D:\\Models", "D:\\Models2"), false);
});

test("s20_41_adding_a_folder_writes_its_text_once", () => {
  assert.deepEqual(edited(LIST, { kind: "add", path: "  F:\\New  " }), [...LIST, "F:\\New"]);
  assert.equal(edited(LIST, { kind: "add", path: "d:\\models" }), null, "already listed: no change");
  assert.equal(edited(LIST, { kind: "add", path: "/home/me/models" }), null);
  assert.equal(edited(LIST, { kind: "add", path: "   " }), null, "nothing typed: no change");
  assert.deepEqual(edited([], { kind: "add", path: "F:\\New" }), ["F:\\New"]);
});

test("s20_41_removing_a_folder_leaves_the_others_as_written", () => {
  assert.deepEqual(edited(LIST, { kind: "remove", index: 1, path: "E:\\More models" }), ["D:\\Models", 7, "  /home/me/models  "]);
  // The list moved since it was shown: the folder is found by its path.
  assert.deepEqual(edited(LIST, { kind: "remove", index: 0, path: "/home/me/models" }), ["D:\\Models", { path: "E:\\More models", subfolders: true }, 7]);
  assert.equal(edited(LIST, { kind: "remove", index: 0, path: "Z:\\gone" }), null);
  assert.deepEqual(edited(["D:\\Models"], { kind: "remove", index: 0, path: "D:\\Models" }), [], "the last folder leaves an empty list");
});

test("s20_41_subfolders_written_as_path_and_subfolders", () => {
  assert.deepEqual(edited(LIST, { kind: "subfolders", index: 0, path: "D:\\Models", on: true }), [
    { path: "D:\\Models", subfolders: true },
    { path: "E:\\More models", subfolders: true },
    7,
    "  /home/me/models  ",
  ]);
  assert.deepEqual(edited(LIST, { kind: "subfolders", index: 1, path: "E:\\More models", on: false }), ["D:\\Models", "E:\\More models", 7, "  /home/me/models  "]);
  assert.equal(edited(LIST, { kind: "subfolders", index: 0, path: "D:\\Models", on: false }), null, "already so: no change");
  assert.equal(edited(LIST, { kind: "subfolders", index: 1, path: "E:\\More models", on: true }), null);
  assert.equal(edited(LIST, { kind: "subfolders", index: 0, path: "Z:\\gone", on: true }), null);
});

test("s20_41_the_change_is_made_on_local_scan_dirs_alone", () => {
  assert.deepEqual(SCAN_DIRS, ["local", "scan_dirs"]);
  const add = scanDirsChange({ kind: "add", path: "F:\\New" });
  assert.deepEqual(add(["D:\\Models"]), ["D:\\Models", "F:\\New"]);
  assert.deepEqual(add(undefined), ["F:\\New"], "no folders written yet");
  assert.deepEqual(add("odd"), ["F:\\New"]);
  assert.equal(scanDirsChange({ kind: "add", path: "d:\\models" })(["D:\\Models"]), undefined, "nothing to change");
});
