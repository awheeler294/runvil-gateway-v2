// The computer's memory for the fit badge (system.ts): read from
// `GET /admin/system` as the pills read it (S-20.8), a value an answer
// leaves out keeps the last one, and the owner's badge rule (S-20.10):
// need = size × 1.2; "Fits GPU" below the first card's free memory,
// "Partial offload" below its total, "CPU only" below the computer's free
// memory, else "Too large". Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Memory, diskStore, fitFor, memoryStore, merged, readDiskFree, readMemory } from "./system.ts";

const GB = 1e9;

const ARC: Memory = { card: { free: 8 * GB, total: 9 * GB }, ramFree: 12 * GB };

test("s20_10_the_fit_badge_follows_the_owners_rule_at_each_boundary", () => {
  // need = size × 1.2, compared with "below" (strictly).
  const cases: [number, string | undefined, string | undefined][] = [
    [6 * GB, "Fits GPU", "ok"], // 7.2 < 8
    [8 * GB / 1.2, "Partial offload", "tight"], // need = 8: not below free
    [7 * GB, "Partial offload", "tight"], // 8.4 < 9
    [7.5 * GB, "CPU only", "tight"], // 9 is not below 9; 9 < 12
    [10 * GB, "Too large", "no"], // 12 is not below 12
    [50 * GB, "Too large", "no"],
  ];
  for (const [size, label, tone] of cases) {
    const fit = fitFor(size, ARC);
    assert.equal(fit?.label, label, `${size / GB} GB`);
    assert.equal(fit?.tone, tone, `${size / GB} GB`);
  }
});

test("s20_10_with_no_card_the_badge_is_cpu_only_or_too_large", () => {
  const noCard: Memory = { card: null, ramFree: 12 * GB };
  assert.equal(fitFor(1 * GB, noCard)?.label, "CPU only");
  assert.equal(fitFor(20 * GB, noCard)?.label, "Too large");
});

test("s20_10_no_badge_when_a_needed_memory_figure_is_not_known_and_size_0_follows_the_rule", () => {
  assert.equal(fitFor(0, ARC)?.label, "Fits GPU", "size 0 (not downloaded): the rule as S-20.10 writes it");
  assert.equal(fitFor(-1, ARC), undefined);
  assert.equal(fitFor(Number.NaN, ARC), undefined);
  assert.equal(fitFor(GB, { card: undefined, ramFree: 12 * GB }), undefined, "before the first answer");
  assert.equal(fitFor(GB, { card: { free: null, total: 9 * GB }, ramFree: 12 * GB }), undefined);
  assert.equal(fitFor(7 * GB, { card: { free: 8 * GB, total: null }, ramFree: 12 * GB }), undefined);
  assert.equal(fitFor(GB, { card: { free: 8 * GB, total: null }, ramFree: undefined })?.label, "Fits GPU");
  assert.equal(fitFor(20 * GB, { card: null, ramFree: undefined }), undefined, "never 'Too large' on a guess");
});

test("s20_8_s20_10_memory_is_read_from_the_system_answer_and_never_crashes_on_bad_fields", () => {
  assert.deepEqual(
    readMemory({
      ram: { total_bytes: 16 * GB, free_bytes: 12 * GB },
      gpus: [
        { index: 0, total_bytes: 9 * GB, free_bytes: 8 * GB },
        { index: 1, total_bytes: 99 * GB, free_bytes: 99 * GB },
      ],
    }),
    ARC,
    "the first card",
  );
  assert.deepEqual(readMemory({ gpus: [], ram: { free_bytes: 5 } }), { card: null, ramFree: 5 });
  assert.deepEqual(readMemory({ gpus: [null], ram: null }), { card: { free: null, total: null }, ramFree: undefined });
  assert.deepEqual(readMemory({ gpus: [{ free_bytes: -1, total_bytes: "9" }], ram: { free_bytes: -3 } }), {
    card: { free: null, total: null },
    ramFree: undefined,
  });
  for (const bad of [undefined, null, 4, "x", [], {}, { gpus: {} }]) {
    assert.deepEqual(readMemory(bad), { card: undefined, ramFree: undefined }, JSON.stringify(bad));
  }
});

test("s20_8_a_value_an_answer_leaves_out_keeps_the_last_one", () => {
  assert.deepEqual(merged(ARC, { card: undefined, ramFree: undefined }), ARC);
  assert.deepEqual(merged(ARC, { card: null, ramFree: undefined }), { card: null, ramFree: 12 * GB });
  assert.deepEqual(merged(ARC, { card: undefined, ramFree: 3 }), { ...ARC, ramFree: 3 });
});

test("s20_8_s20_10_the_memory_comes_from_the_pills_system_answers_with_no_timer_of_its_own", () => {
  // A stand-in for the one /admin/system source the pills watch.
  let answer: unknown;
  const watchers = new Set<(now: unknown) => void>();
  const system = {
    now: () => answer,
    watch(watcher: (now: unknown) => void) {
      watchers.add(watcher);
      watcher(answer);
      return () => watchers.delete(watcher);
    },
  };
  const tell = (next: unknown): void => {
    answer = next;
    for (const watcher of watchers) {
      watcher(next);
    }
  };
  const store = memoryStore(system);
  assert.equal(watchers.size, 0, "nothing is watched before the screen watches");
  const heard: Memory[] = [];
  const stop = store.watch((now) => heard.push(now));
  assert.equal(watchers.size, 1, "it watches the shared answers, with no timer of its own");
  tell({ gpus: [], ram: { free_bytes: 7 } });
  tell({ ram: null });
  assert.deepEqual(heard, [
    { card: undefined, ramFree: undefined },
    { card: null, ramFree: 7 },
  ], "a value an answer leaves out keeps the last one");
  stop();
  assert.equal(watchers.size, 0, "its watch stops with the last watcher");
});

test("s20_16_the_free_disk_space_is_read_from_the_same_answers", () => {
  assert.equal(readDiskFree({ disk: { free_gb: 230.5 } }), 230.5e9);
  for (const bad of [undefined, null, {}, { disk: null }, { disk: { free_gb: -1 } }, { disk: { free_gb: "9" } }]) {
    assert.equal(readDiskFree(bad), undefined, JSON.stringify(bad));
  }
  let watcher: ((now: unknown) => void) | undefined;
  const store = diskStore({
    now: () => undefined,
    watch(next) {
      watcher = next;
      return () => {
        watcher = undefined;
      };
    },
  });
  const heard: (number | undefined)[] = [];
  const stop = store.watch((now) => heard.push(now));
  watcher?.({ disk: { free_gb: 2 } });
  watcher?.({ disk: null });
  assert.deepEqual(heard, [undefined, 2e9], "a value an answer leaves out keeps the last one");
  stop();
  assert.equal(watcher, undefined, "its watch stops with the last watcher");
});
