// The shared-state helper (store.ts): watchers hear only real changes, and
// the store's work (its timers) runs only while someone watches
// (OVERNIGHT-DECISIONS.md, entries 2 and 3). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { makeStore } from "./store.ts";

test("s20_9_a_store_tells_its_watchers_only_when_the_value_changed", () => {
  const made = makeStore<{ rows: string[] }>({ rows: [] }, () => () => {});
  const heard: string[][] = [];
  const stop = made.store.watch((now) => heard.push([...now.rows]));
  assert.deepEqual(heard, [[]], "told at once");
  made.set({ rows: ["a"] });
  made.set({ rows: ["a"] });
  made.set({ rows: ["a", "b"] });
  assert.deepEqual(heard, [[], ["a"], ["a", "b"]], "the same value again is not a change");
  assert.deepEqual(made.store.now(), { rows: ["a", "b"] });
  stop();
  made.set({ rows: [] });
  assert.equal(heard.length, 3, "a watcher that stopped hears nothing more");
});

test("s20_5_a_stores_work_runs_only_while_watched_and_stops_with_the_last_watcher", () => {
  let running = 0;
  let starts = 0;
  const made = makeStore(0, () => {
    starts += 1;
    running += 1;
    return () => {
      running -= 1;
    };
  });
  assert.equal(running, 0, "nothing runs before anyone watches");
  const first = made.store.watch(() => {});
  const second = made.store.watch(() => {});
  assert.equal(running, 1, "one run for every watcher");
  first();
  first();
  assert.equal(running, 1, "a stop called twice counts once");
  second();
  assert.equal(running, 0, "the last watcher's stop stops the work");
  const again = made.store.watch(() => {});
  assert.equal(running, 1);
  assert.equal(starts, 2, "watched again, it starts again");
  again();
  assert.equal(running, 0);
});
