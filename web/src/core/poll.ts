// A timer for a screen, part or service that asks the Gateway again and
// again (S-20.5, S-20.6, S-20.8). Each keeps its own; no file lists them. A
// timer asks only while the page is showing and the page may call; while the
// Gateway cannot be reached it asks every 5 seconds. A call whose answer
// never comes (the page sets no time limit of its own, S-20.4) does not stop
// the next ask. Every timer returns a stop that leaves no timer or listener
// behind (OVERNIGHT-DECISIONS.md, entry 3), and the timers of one route can
// be asked to ask again at once (after a load or unload, S-20.8, S-20.11).

import { forget, live } from "./api.ts";
import { isUnreachable } from "./notices.ts";
import type { Stop } from "./store.ts";

/** How often to ask while the Gateway cannot be reached (S-20.6). */
export const UNREACHABLE_MS = 5_000;

/** What a timer needs from the page; the page's own, or a test's. */
export interface PollEnv {
  /** Whether the page may call. */
  live(): boolean;
  /** Whether the last call found no Gateway. */
  unreachable(): boolean;
  /** Whether the browser tab or Workshop's panel is showing. */
  showing(): boolean;
  /** Runs `run` once when the page shows; the stop removes the listener. */
  whenShown(run: () => void): Stop;
  setTimeout(run: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

/** The page's own: its document and timers. */
const PAGE: PollEnv = {
  live,
  unreachable: isUnreachable,
  showing: () => document.visibilityState === "visible",
  whenShown(run) {
    document.addEventListener("visibilitychange", run, { once: true });
    return () => document.removeEventListener("visibilitychange", run);
  },
  setTimeout: (run, ms) => setTimeout(run, ms),
  clearTimeout: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/** A running timer. */
export interface Repeater {
  /** Stops it for good: no timer or listener remains. */
  stop(): void;
  /** Asks at once, then again `intervalMs` later. */
  now(): void;
}

/**
 * Runs `task` now and then every `intervalMs` (every 5 seconds while the
 * Gateway cannot be reached), only while the page is showing. The next run
 * comes `intervalMs` after this one at the latest, even if this one is
 * still waiting. It stops for good once the page may no longer call
 * (S-20.3), or when stopped.
 */
export function repeat(intervalMs: number, task: () => Promise<void>, env: PollEnv): Repeater {
  let stopped = false;
  let round = 0;
  const timers = new Set<unknown>();
  let unwatch: Stop | undefined;
  const clear = (): void => {
    for (const timer of timers) {
      env.clearTimeout(timer);
    }
    timers.clear();
    unwatch?.();
    unwatch = undefined;
  };
  const later = (delay: number, run: () => void): void => {
    const timer = env.setTimeout(() => {
      timers.delete(timer);
      run();
    }, delay);
    timers.add(timer);
  };
  const tick = (): void => {
    clear();
    if (stopped || !env.live()) {
      return;
    }
    if (!env.showing()) {
      unwatch = env.whenShown(tick);
      return;
    }
    round += 1;
    const mine = round;
    const go = (delay: number): void => {
      // Only the newest ask sets the next one, once.
      if (mine === round && !stopped) {
        round += 1;
        clear();
        later(delay, tick);
      }
    };
    later(intervalMs, () => go(0));
    void task()
      .catch(() => undefined)
      .finally(() => go(env.unreachable() ? Math.min(intervalMs, UNREACHABLE_MS) : intervalMs));
  };
  tick();
  return {
    stop() {
      stopped = true;
      clear();
    },
    now: () => tick(),
  };
}

/** The running timers of each route, for [`askAgain`]. */
const byRoute = new Map<string, Set<Repeater>>();

/**
 * [`repeat`] on the page (or `env`); when `route` is given (such as
 * `/admin/system`), [`askAgain`] with that route makes it ask at once.
 * Gives the stop.
 */
export function every(intervalMs: number, task: () => Promise<void>, route?: string, env: PollEnv = PAGE): Stop {
  const repeater = repeat(intervalMs, task, env);
  if (route === undefined) {
    return () => repeater.stop();
  }
  const own = byRoute.get(route) ?? new Set<Repeater>();
  byRoute.set(route, own);
  own.add(repeater);
  return () => {
    repeater.stop();
    own.delete(repeater);
    if (own.size === 0 && byRoute.get(route) === own) {
      byRoute.delete(route);
    }
  };
}

/** How many running timers ask `route` (for the tests). */
export function asking(route: string): number {
  return byRoute.get(route)?.size ?? 0;
}

/** How many routes have running timers (for the tests). */
export function routes(): number {
  return byRoute.size;
}

/**
 * Makes every timer of `route` ask at once, with a fresh call: an answer
 * kept for identical asks (api.ts) is not used.
 */
export function askAgain(route: string): void {
  forget(route);
  for (const repeater of byRoute.get(route) ?? []) {
    repeater.now();
  }
}
