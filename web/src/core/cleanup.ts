// One place a screen or part collects what it must undo when it goes away
// (watches, timers, runs in flight), so closing it is one call.

import type { Stop, Watchable } from "./store.ts";

/** What a screen or part has collected to undo. */
export interface Cleanup {
  /** Keeps `stop` to run on `run`; if `run` already ran, runs it now. */
  add(stop: Stop): void;
  /** Watches `store`, calling `watcher` now and at every change, until `run`. */
  watch<T>(store: Watchable<T>, watcher: (now: T) => void): void;
  /** Runs every kept clean-up once, last added first; a later call does nothing. */
  run(): void;
}

/** An empty clean-up. */
export function makeCleanup(): Cleanup {
  const kept: Stop[] = [];
  let done = false;
  const attempt = (stop: Stop): void => {
    try {
      stop();
    } catch (error) {
      // One failing clean-up must not stop the others.
      console.error("a clean-up failed", error);
    }
  };
  const cleanup: Cleanup = {
    add(stop) {
      if (done) {
        attempt(stop);
        return;
      }
      kept.push(stop);
    },
    watch(store, watcher) {
      cleanup.add(store.watch(watcher));
    },
    run() {
      done = true;
      for (const stop of kept.splice(0).reverse()) {
        attempt(stop);
      }
    },
  };
  return cleanup;
}
