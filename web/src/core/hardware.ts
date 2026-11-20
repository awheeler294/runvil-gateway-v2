// The one source of `GET /admin/system` answers (S-12.10): the hardware
// pills (S-20.8) and the fit badge's memory (S-20.10) watch it, so one
// timer makes one call every 15 seconds while the page is showing, however
// many watch. It asks again at once after a load or unload (`askAgain`).

import { get } from "./api.ts";
import { every } from "./poll.ts";
import { type Stop, type Watchable, makeStore } from "./store.ts";

/** The route the pills and the badge read (S-12.10). */
export const SYSTEM = "/admin/system";

/** How often it is asked while showing (S-20.8). */
export const HARDWARE_EVERY_MS = 15_000;

/** What the source needs: the page's own, or a test's. */
export interface SystemDeps {
  /** `GET /admin/system`: its JSON, or `undefined` (the reason shown). */
  ask(): Promise<unknown>;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
}

/**
 * A source of `/admin/system` answers on `deps`: the last answer
 * (`undefined` until one came), asked only while watched.
 */
export function systemSource(deps: SystemDeps): Watchable<unknown> {
  const made = makeStore<unknown>(undefined, () =>
    deps.every(HARDWARE_EVERY_MS, async () => {
      const answer = await deps.ask();
      if (answer !== undefined) {
        made.set(answer);
      }
    }),
  );
  return made.store;
}

/** The page's answers. */
export const systemAnswers: Watchable<unknown> = systemSource({
  ask: () => get(SYSTEM),
  every: (intervalMs, task) => every(intervalMs, task, SYSTEM),
});
