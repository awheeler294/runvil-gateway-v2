// The Runvil cloud model sheet for Add a model, Remote (S-20.19), from
// `GET /admin/cloud-models` (S-16.30): one store the providers screen
// watches. While the sheet is still downloading (503 `cloud_models_loading`)
// it is asked again every second, only while a screen watches and the page
// is showing (decision 454); a sheet read is not asked again until a
// screen opens it anew. With no sheet (502) the message is kept, to show
// with Refresh. Refresh (`POST /admin/cloud-models/refresh`, S-16.31) runs
// one at a time; a failed one shows its message as a red notice and keeps
// the sheet in use.

import type { Answer } from "../core/bridge.ts";
import type { PathOf } from "../core/api.ts";
import { report, send, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import { jsonBody, readRefusal } from "./refusals.ts";
import { type Sheet, readSheet } from "./sheet-read.ts";

/** The routes (S-16.30, S-16.31). */
export const CLOUD_MODELS = "/admin/cloud-models";
export const REFRESH = "/admin/cloud-models/refresh";

/** How often the sheet is asked while it is still downloading (S-20.19). */
export const LOADING_EVERY_MS = 1_000;

/**
 * What the providers screen shows: not read yet (`unknown`), still
 * downloading (`loading`, "Loading the cloud model sheet…"), no sheet
 * (`missing`, with its `message`), or the sheet (`ready`).
 */
export interface SheetView {
  readonly phase: "unknown" | "loading" | "missing" | "ready";
  readonly sheet: Sheet | null;
  readonly message: string | null;
  /** A Refresh is waiting for its answer. */
  readonly refreshing: boolean;
}

/** What the store needs: the page's own, or a test's. */
export interface SheetDeps {
  send<M extends "GET" | "POST">(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner, S-20.3). */
  report(answer: Answer | undefined): unknown;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  notify(kind: "success" | "error", text: string): void;
}

/** The sheet's store. */
export interface SheetStore extends Watchable<SheetView> {
  /** Downloads the sheet again (one at a time) and waits for it. */
  refresh(): Promise<void>;
}

/** What an answer of either route says, or `undefined` when it is for the page's own reading. */
function readAnswer(answer: Answer | undefined): { sheet: Sheet } | { code: string; message: string } | "unreadable" | undefined {
  if (answer !== undefined && answer.status >= 200 && answer.status < 300) {
    const sheet = readSheet(jsonBody(answer));
    return sheet === undefined ? "unreadable" : { sheet };
  }
  const refusal = readRefusal(answer);
  return refusal === undefined ? undefined : { code: refusal.code, message: refusal.message };
}

/** A sheet store on `deps`. */
export function sheetStore(deps: SheetDeps): SheetStore {
  let fresh = true;
  let refreshing: Promise<void> | undefined;
  const made = makeStore<SheetView>({ phase: "unknown", sheet: null, message: null, refreshing: false }, () => {
    fresh = true;
    return deps.every(LOADING_EVERY_MS, async () => {
      const phase = made.store.now().phase;
      if (fresh || phase === "unknown" || phase === "loading") {
        fresh = false;
        await ask();
      }
    });
  });
  const change = (next: Partial<SheetView>): void => made.set({ ...made.store.now(), ...next });

  async function ask(): Promise<void> {
    const answer = await deps.send("GET", CLOUD_MODELS, null);
    const read = readAnswer(answer);
    if (read === undefined) {
      deps.report(answer);
    } else if (read === "unreadable") {
      deps.notify("error", unreadable(answer?.status ?? 0));
    } else if ("sheet" in read) {
      change({ phase: "ready", sheet: read.sheet, message: null });
    } else if (made.store.now().sheet !== null) {
      // A sheet is shown: it stays.
    } else if (read.code === "cloud_models_loading") {
      change({ phase: "loading" });
    } else if (read.code === "cloud_models_unavailable") {
      change({ phase: "missing", message: read.message });
    } else {
      // Any other refusal is not "no sheet": shown as S-20.6 says, and asked again.
      deps.report(answer);
    }
  }

  async function refresh(): Promise<void> {
    change({ refreshing: true });
    try {
      const answer = await deps.send("POST", REFRESH, null);
      const read = readAnswer(answer);
      if (read === undefined) {
        deps.report(answer);
      } else if (read === "unreadable") {
        deps.notify("error", unreadable(answer?.status ?? 0));
      } else if ("sheet" in read) {
        change({ phase: "ready", sheet: read.sheet, message: null });
      } else {
        deps.notify("error", read.message);
      }
    } finally {
      refreshing = undefined;
      change({ refreshing: false });
    }
  }

  return {
    ...made.store,
    refresh() {
      refreshing ??= refresh();
      return refreshing;
    },
  };
}

/** The page's sheet. */
export const sheet: SheetStore = sheetStore({
  send,
  report,
  every: (intervalMs, task) => every(intervalMs, task, CLOUD_MODELS),
  notify,
});
