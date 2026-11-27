// The model folders (scan-folders.ts; S-20.41, S-19.18, S-19.20, S-2.6):
// `GET /admin/config`'s `local.scan_dirs` entries and its folders report,
// read field by field; the staged edit's entries; the suggested folders;
// the store asked every 5 seconds only while watched (decision 530).
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  FOLDERS_EVERY_MS,
  type ScanFoldersDeps,
  readScanFolders,
  readSuggested,
  scanDirsOf,
  scanFoldersStore,
  stagedScanDirs,
} from "./scan-folders.ts";

const ANSWER = {
  config: { local: { scan_dirs: ["D:\\Models", { path: "E:\\More models", subfolders: true }, 3] } },
  settings: {
    "local.scan_dirs": {
      value: [],
      folders: [
        { path: "D:\\Models", subfolders: false, source: "file", status: "ok", models: ["D:\\Models\\a.gguf", "D:\\Models\\b.gguf"] },
        { path: "E:\\More models", subfolders: true, source: "file", status: "missing", models: [] },
        { path: "C:\\run", subfolders: false, source: "command_line", status: "partial", models: ["x"] },
        { path: "", source: "file", status: "ok" },
        null,
        { path: "F:\\odd", source: "elsewhere", status: 4, models: "x" },
      ],
    },
  },
  revision: "r1",
};

test("s20_41_s19_18_the_folders_and_their_report_are_read_field_by_field", () => {
  assert.deepEqual(readScanFolders(ANSWER), {
    known: true,
    entries: ["D:\\Models", { path: "E:\\More models", subfolders: true }, 3],
    folders: [
      { path: "D:\\Models", subfolders: false, source: "file", status: "ok", models: 2 },
      { path: "E:\\More models", subfolders: true, source: "file", status: "missing", models: 0 },
      { path: "C:\\run", subfolders: false, source: "command_line", status: "partial", models: 1 },
      { path: "F:\\odd", subfolders: false, source: "file", status: "", models: 0 },
    ],
  });
  assert.deepEqual(readScanFolders({ config: {}, settings: {} }), { known: true, entries: [], folders: [] });
  for (const bad of [undefined, null, 3, [], {}, { config: [] }, { settings: {} }]) {
    assert.equal(readScanFolders(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_41_the_entries_of_a_document", () => {
  assert.deepEqual(scanDirsOf({ local: { scan_dirs: ["a", { path: "b" }] } }), ["a", { path: "b" }]);
  for (const none of [null, {}, { local: 3 }, { local: { scan_dirs: "a" } }]) {
    assert.deepEqual(scanDirsOf(none), [], JSON.stringify(none));
  }
});

test("s20_41_s20_21_the_staged_entries_only_while_an_edit_is_staged", () => {
  const config = { local: { scan_dirs: ["F:\\New"] } };
  assert.deepEqual(stagedScanDirs({ dirty: true, review: { pending: true, config } }), ["F:\\New"]);
  assert.deepEqual(stagedScanDirs({ dirty: true, review: { pending: true, config: {} } }), []);
  assert.equal(stagedScanDirs({ dirty: false, review: null }), null);
  assert.equal(stagedScanDirs({ dirty: true, review: null }), null, "not read yet: the saved list shows");
  assert.equal(stagedScanDirs({ dirty: true, review: { pending: false, config: null } }), null);
});

test("s20_41_s19_20_the_suggested_folders_are_read", () => {
  assert.deepEqual(readSuggested({ folders: ["C:\\Users\\me\\.lmstudio\\models", "", 3, "C:\\o"] }), ["C:\\Users\\me\\.lmstudio\\models", "C:\\o"]);
  assert.deepEqual(readSuggested({ folders: [] }), []);
  for (const bad of [undefined, null, {}, { folders: "x" }]) {
    assert.equal(readSuggested(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_41_the_folders_are_asked_every_5_seconds_only_while_watched", async () => {
  const asked: boolean[] = [];
  let interval = 0;
  let stopped = 0;
  let unreadable = 0;
  let answer: unknown = ANSWER;
  const deps: ScanFoldersDeps = {
    ask(fresh) {
      asked.push(fresh);
      return Promise.resolve(answer);
    },
    every(ms, task) {
      interval = ms;
      void task();
      return () => void (stopped += 1);
    },
    unreadable: () => void (unreadable += 1),
  };
  const store = scanFoldersStore(deps);
  assert.equal(interval, 0, "nothing asked before a screen watches");
  assert.equal(store.now().known, false);
  const stop = store.watch(() => undefined);
  assert.equal(interval, FOLDERS_EVERY_MS);
  assert.equal(FOLDERS_EVERY_MS, 5_000);
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(store.now().known, true);
  assert.equal(store.now().folders.length, 4);
  await store.refresh();
  assert.deepEqual(asked, [false, true]);
  answer = { nothing: true };
  await store.refresh();
  assert.equal(unreadable, 1);
  assert.equal(store.now().folders.length, 4, "an unreadable answer keeps the last list");
  stop();
  assert.equal(stopped, 1);
});
