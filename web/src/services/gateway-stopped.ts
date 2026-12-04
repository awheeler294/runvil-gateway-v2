// Whether the Gateway has been stopped from this page (S-20.28): set by the
// Stop box when the Gateway accepts the stop, watched by the Settings screen
// so it takes its side list away. It never goes back to false: the page asks
// for nothing more until it is opened again from the tray.

import { type Watchable, makeStore } from "../core/store.ts";

const made = makeStore<boolean>(false, () => () => undefined);

/** Whether the Gateway has been stopped from this page. */
export const stopped: Watchable<boolean> = made.store;

/** Records that the Gateway accepted the stop. */
export function markStopped(): void {
  made.set(true);
}
