// The model list's store (library.ts): `GET /admin/library` read without
// ever crashing on a bad or missing field, asked every 5 s only while
// watched, changes told only when the answer changed, and no timer left
// after the last watcher goes (S-20.9, S-20.5). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { LIST_EVERY_MS, type Library, type LibraryRow, libraryStore, readLibrary } from "./library.ts";

/** A whole row as the Gateway gives it (S-9.7). */
const QWEN = {
  name: "qwen3-4b",
  title: "Qwen3-4B-GGUF",
  author: "Qwen",
  quant: "Q4_K_M",
  repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M",
  downloaded: true,
  size_bytes: 2_497_281_120,
  location: "gateway",
  removable: true,
  files: [""],
  added_by: "config",
  state: "ready",
  error: null,
  loaded: true,
  reload_required: false,
};

const QWEN_ROW: LibraryRow = {
  name: "qwen3-4b",
  title: "Qwen3-4B-GGUF",
  author: "Qwen",
  quant: "Q4_K_M",
  repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M",
  downloaded: true,
  sizeBytes: 2_497_281_120,
  state: "ready",
  error: null,
  loaded: true,
  removable: true,
  file: null,
};

test("s20_34_s3_9_a_rows_first_file_is_kept_and_a_hidden_path_reads_as_none", () => {
  const files = (value: unknown) => readLibrary({ models: [{ ...QWEN, files: value }] })?.[0]?.file;
  assert.equal(files(["D:\\AI\\models\\a.gguf", "D:\\AI\\models\\mmproj.gguf"]), "D:\\AI\\models\\a.gguf");
  assert.equal(files([""]), null, "paths are hidden from key holders (S-3.9)");
  assert.equal(files(null), null);
  assert.equal(files([3]), null);
  assert.equal(files("D:\\a.gguf"), null);
});

test("s20_9_the_list_is_read_from_the_library_in_its_order", () => {
  const other = { ...QWEN, name: "other", title: "Other", loaded: false, state: "failed", error: "it broke" };
  assert.deepEqual(readLibrary({ models: [QWEN, other] }), [
    QWEN_ROW,
    { ...QWEN_ROW, name: "other", title: "Other", loaded: false, state: "failed", error: "it broke" },
  ]);
  assert.deepEqual(readLibrary({ models: [] }), []);
});

test("s20_9_bad_or_missing_fields_never_crash_the_list", () => {
  for (const bad of [undefined, null, 3, "x", [], {}, { models: null }, { models: {} }, { models: "x" }]) {
    assert.equal(readLibrary(bad), undefined, JSON.stringify(bad));
  }
  const rows = readLibrary({
    models: [
      null,
      7,
      [],
      {},
      { name: "" },
      { name: 5 },
      {
        name: "odd",
        title: 3,
        author: null,
        quant: [],
        repo: 4,
        downloaded: "yes",
        size_bytes: -5,
        state: {},
        error: 9,
        loaded: "true",
        removable: "yes",
      },
      { name: "big", title: "", size_bytes: Number.POSITIVE_INFINITY, downloaded: true },
    ],
  });
  assert.deepEqual(rows, [
    {
      name: "odd",
      title: "odd",
      author: "",
      quant: "",
      repo: null,
      downloaded: false,
      sizeBytes: 0,
      state: "unloaded",
      error: null,
      loaded: false,
      removable: false,
      file: null,
    },
    {
      name: "big",
      title: "big",
      author: "",
      quant: "",
      repo: null,
      downloaded: true,
      sizeBytes: 0,
      state: "unloaded",
      error: null,
      loaded: false,
      removable: false,
      file: null,
    },
  ]);
});

/** A store on fake timers and a fake Gateway. */
function fakeStore() {
  const timers = new Map<number, () => Promise<void>>();
  let next = 0;
  const answers: unknown[] = [];
  const asked: boolean[] = [];
  let unreadable = 0;
  const pendingAnswers: ((value: unknown) => void)[] = [];
  let hold = false;
  const store = libraryStore({
    ask(fresh) {
      asked.push(fresh);
      if (hold) {
        return new Promise((done) => pendingAnswers.push(done));
      }
      return Promise.resolve(answers.shift());
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, LIST_EVERY_MS);
      next += 1;
      const id = next;
      timers.set(id, task);
      void task();
      return () => timers.delete(id);
    },
    unreadable: () => {
      unreadable += 1;
    },
  });
  return {
    store,
    answers,
    asked,
    timers: () => timers.size,
    tick: async () => {
      for (const task of timers.values()) {
        await task();
      }
    },
    unreadable: () => unreadable,
    hold(on: boolean) {
      hold = on;
    },
    pendingAnswers,
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

test("s20_9_s20_5_the_list_is_asked_only_while_watched_and_told_only_when_it_changed", async () => {
  const fake = fakeStore();
  assert.equal(fake.timers(), 0, "nothing is asked before the screen watches");
  const heard: Library[] = [];
  fake.answers.push({ models: [QWEN] });
  const stop = fake.store.watch((now) => heard.push(now));
  await settle();
  assert.deepEqual(heard, [
    { known: false, rows: [] },
    { known: true, rows: [QWEN_ROW] },
  ]);
  fake.answers.push({ models: [QWEN] });
  await fake.tick();
  assert.equal(heard.length, 2, "the same answer is not a change, so nothing is redrawn");
  fake.answers.push({ rows: "no" });
  await fake.tick();
  assert.equal(fake.unreadable(), 1, "an answer of another shape gets S-20.6's notice");
  assert.equal(heard.length, 2, "and the list stays as it was");
  fake.answers.push(undefined);
  await fake.tick();
  assert.equal(fake.unreadable(), 1, "no answer (its reason already shown) is not read");
  fake.answers.push({ models: [] });
  await fake.tick();
  assert.deepEqual(heard.at(-1), { known: true, rows: [] });
  stop();
  assert.equal(fake.timers(), 0, "no timer remains after the last watcher goes");
  assert.deepEqual(fake.asked, [false, false, false, false, false]);
});

test("s20_11_a_refresh_asks_afresh_and_an_older_answer_never_replaces_a_newer_one", async () => {
  const fake = fakeStore();
  fake.hold(true);
  const heard: Library[] = [];
  const stop = fake.store.watch((now) => heard.push(now));
  assert.equal(fake.pendingAnswers.length, 1, "the timer's ask is out");
  const refreshed = fake.store.refresh();
  assert.deepEqual(fake.asked, [false, true], "a refresh asks with a fresh call");
  fake.pendingAnswers[1]?.({ models: [QWEN] });
  await refreshed;
  fake.pendingAnswers[0]?.({ models: [{ ...QWEN, loaded: false }] });
  await settle();
  assert.deepEqual(heard.at(-1), { known: true, rows: [QWEN_ROW] }, "the older answer came last and is dropped");
  stop();
});
