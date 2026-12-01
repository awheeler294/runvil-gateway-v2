import assert from "node:assert/strict";
import { test } from "node:test";
import { makeCleanup } from "./cleanup.ts";

test("cleanup runs each clean-up once, in reverse order", () => {
  const log: string[] = [];
  const cleanup = makeCleanup();
  cleanup.add(() => log.push("a"));
  cleanup.add(() => log.push("b"));
  cleanup.run();
  cleanup.run();
  assert.deepEqual(log, ["b", "a"]);
});

test("cleanup runs one added after it ran at once", () => {
  const log: string[] = [];
  const cleanup = makeCleanup();
  cleanup.run();
  cleanup.add(() => log.push("late"));
  assert.deepEqual(log, ["late"]);
});

test("cleanup keeps going when one clean-up throws", () => {
  const log: string[] = [];
  const cleanup = makeCleanup();
  cleanup.add(() => log.push("a"));
  cleanup.add(() => {
    throw new Error("boom");
  });
  cleanup.add(() => log.push("c"));
  cleanup.run();
  assert.deepEqual(log, ["c", "a"]);
});

test("cleanup watch stops watching when it runs", () => {
  const watchers = new Set<(now: number) => void>();
  const store = {
    now: () => 1,
    watch(watcher: (now: number) => void) {
      watchers.add(watcher);
      watcher(1);
      return () => void watchers.delete(watcher);
    },
  };
  const seen: number[] = [];
  const cleanup = makeCleanup();
  cleanup.watch(store, (now) => seen.push(now));
  for (const watcher of watchers) watcher(2);
  cleanup.run();
  for (const watcher of watchers) watcher(3);
  assert.deepEqual(seen, [1, 2]);
});
