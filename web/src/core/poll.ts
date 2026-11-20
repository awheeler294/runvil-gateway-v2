// A timer for a screen or part that asks the Gateway again and again
// (S-20.5, S-20.6, S-20.8). Each keeps its own; no file lists them. A timer
// asks only while the page is showing and the page may call; while the
// Gateway cannot be reached it asks every 5 seconds. A call whose answer
// never comes (the page sets no time limit of its own, S-20.4) does not
// stop the next ask.

import { live } from "./api.ts";
import { isUnreachable } from "./notices.ts";

/** How often to ask while the Gateway cannot be reached (S-20.6). */
export const UNREACHABLE_MS = 5_000;

/** Whether the browser tab or Workshop's panel is showing. */
function showing(): boolean {
  return document.visibilityState === "visible";
}

/**
 * Runs `task` now and then every `intervalMs` (every 5 seconds while the
 * Gateway cannot be reached), only while the page is showing. The next run
 * comes `intervalMs` after this one at the latest, even if this one is
 * still waiting. It stops for good once the page may no longer call
 * (S-20.3).
 */
export function every(intervalMs: number, task: () => Promise<void>): void {
  const tick = (): void => {
    if (!live()) {
      return;
    }
    if (!showing()) {
      document.addEventListener("visibilitychange", tick, { once: true });
      return;
    }
    let next = false;
    const go = (delay: number): void => {
      if (!next) {
        next = true;
        setTimeout(tick, delay);
      }
    };
    const late = setTimeout(() => go(0), intervalMs);
    void task().finally(() => {
      clearTimeout(late);
      go(isUnreachable() ? Math.min(intervalMs, UNREACHABLE_MS) : intervalMs);
    });
  };
  tick();
}
