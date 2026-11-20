// Shared state for the services (OVERNIGHT-DECISIONS.md, entries 2 and 3):
// a value its watchers are told about when it really changes, and the
// store's own work (such as a timer asking the Gateway) that runs only while
// someone watches. Every watch returns a stop; the last stop stops the work.

/** Undoes a watch, a timer or a listener. Calling it twice does nothing more. */
export type Stop = () => void;

/** A value to read and watch. */
export interface Watchable<T> {
  /** The value now. */
  now(): T;
  /** Calls `watcher` now and at every change; stop it with what it returns. */
  watch(watcher: (now: T) => void): Stop;
}

/** A store and the way to change it, for the service that owns it. */
export interface Made<T> {
  /** What others read and watch. */
  readonly store: Watchable<T>;
  /** Changes the value; watchers hear of it only when it differs. */
  set(next: T): void;
}

/**
 * A store holding `initial`. `start` begins its work when the first watcher
 * comes and gives the stop called when the last one goes. Two values are
 * the same when their JSON is.
 */
export function makeStore<T>(initial: T, start: () => Stop): Made<T> {
  let value = initial;
  let text = JSON.stringify(initial);
  const watchers = new Set<(now: T) => void>();
  let working: Stop | undefined;
  return {
    store: {
      now: () => value,
      watch(watcher) {
        const own = (now: T): void => watcher(now);
        watchers.add(own);
        own(value);
        if (working === undefined) {
          working = start();
        }
        return () => {
          if (!watchers.delete(own) || watchers.size > 0) {
            return;
          }
          const stop = working;
          working = undefined;
          stop?.();
        };
      },
    },
    set(next) {
      const nextText = JSON.stringify(next);
      if (nextText === text) {
        return;
      }
      value = next;
      text = nextText;
      for (const watcher of [...watchers]) {
        watcher(value);
      }
    },
  };
}
