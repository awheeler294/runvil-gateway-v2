// Loading and unloading from the page (S-20.11): the loads and unloads the
// page has sent and not yet seen end, with each load's progress. One store
// the screens share. "Load" sends `POST /admin/load-model` with the model's
// name and nothing else (S-10.5); its progress is asked every 0.7 s
// (`GET /admin/load-progress`, S-10.22), only while a screen watches and the
// page is showing, until the answer, or, when Workshop stopped waiting for
// the answer (it waits 30 s, C-8.4) while the load goes on, until the
// progress says it ended. "Unload" sends `POST /admin/unload-model`
// (S-10.8); during a load it cancels it (S-10.9). "Remove from disk" sends
// `POST /admin/library/remove` (S-20.12) and says what it freed.
// Afterwards the list and the title bar are asked again. A failed load's
// red notice links to its log (decision 538).

import type { Answer } from "../core/bridge.ts";
import type { Method } from "../types/routes.ts";
import type { PathOf } from "../core/api.ts";
import { pageMode, report, send } from "../core/api.ts";
import { SYSTEM } from "../core/hardware.ts";
import { type NoticeExtra, clearLoadFailures, notify } from "../core/notices.ts";
import { askAgain, every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import type { LoadProgress, LoadedModel, RemovedModel } from "../types/api.ts";
import { at, loose } from "./fields.ts";
import { library } from "./library.ts";
import { failedLoadExtra } from "./log-links.ts";
import { readRefusal } from "./refusals.ts";

/** How often a load's progress is asked (S-20.11). */
export const PROGRESS_EVERY_MS = 700;

/** How long the page waits for the list after a load or unload before its buttons work again. */
export const REFRESH_WAIT_MS = 10_000;

/** A load's progress as the page shows it. */
export interface Progress {
  /** The model's state (S-10.1): `downloading`, `loading`, `ready`, … */
  readonly phase: string;
  /** From 0 to 1, or `null` while not known. */
  readonly fraction: number | null;
}

/** A `GET /admin/load-progress` answer as read. */
export interface Reading extends Progress {
  /** The last failure's message, or `null`. */
  readonly error: string | null;
}

/** A load, an unload or a removal sent and not yet ended. */
export type Pending =
  | { readonly kind: "load"; readonly progress: Progress | null; readonly cancelling: boolean }
  | { readonly kind: "unload" }
  | { readonly kind: "remove" };

/** The pending loads and unloads, by model name. */
export type Loads = Readonly<Record<string, Pending>>;

/** The phases whose fraction is the load's own (S-10.22). */
const ACTIVE = new Set(["loading", "downloading"]);

/** A `GET /admin/load-progress` answer, or `undefined` when it is none. */
export function readProgress(value: unknown): Reading | undefined {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  const reply = loose<LoadProgress>(value);
  const phase = reply.phase;
  const fraction = reply.fraction;
  const error = reply.error;
  return {
    phase: typeof phase === "string" ? phase : "loading",
    fraction: typeof fraction === "number" && Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : null,
    error: typeof error === "string" ? error : null,
  };
}

/**
 * The progress to show after `last` for `read`: a fraction only while
 * downloading or loading (a model loaded before keeps 1.0 until its new
 * load starts, S-10.22), 1 once ready, and never lower than the last one
 * shown in the same phase.
 */
export function shownProgress(last: Progress | null, read: Progress): Progress {
  let fraction = read.phase === "ready" ? 1 : ACTIVE.has(read.phase) ? read.fraction : null;
  if (last !== null && last.phase === read.phase && last.fraction !== null && (fraction === null || fraction < last.fraction)) {
    fraction = last.fraction;
  }
  return { phase: read.phase, fraction };
}

/** The names a load unloaded to make room (its `evicted`). */
export function readEvicted(value: unknown): string[] {
  const evicted = loose<LoadedModel>(value).evicted;
  return Array.isArray(evicted)
    ? evicted.filter((name): name is string => typeof name === "string" && name !== "")
    : [];
}

/** The bytes a removal or its preview frees (`freed_bytes`, S-19.24, S-19.28), or `undefined`. */
export function readFreed(value: unknown): number | undefined {
  const freed = loose<RemovedModel>(value).freed_bytes;
  return typeof freed === "number" && Number.isFinite(freed) && freed >= 0 ? freed : undefined;
}

/** A size in GB (10⁹ bytes), one decimal below 100, as the Local screen shows sizes. */
export function gbText(bytes: number): string {
  const gb = bytes / 1e9;
  return `${gb < 100 ? gb.toFixed(1) : Math.round(gb).toString()} GB`;
}

/** The green notice after a removal (S-20.12). */
export function removedText(title: string, freed: number): string {
  return `Removed ${title}: ${gbText(freed)} freed`;
}

/**
 * The preview's body for a model's `repo` (`org/repo:QUANT`, S-20.13):
 * `{"repo": "<org/repo>", "version": "<QUANT>"}`; `null` when it has none.
 */
export function previewBody(repo: string | null): string | null {
  const colon = repo?.lastIndexOf(":") ?? -1;
  if (repo === null || colon <= 0 || colon === repo.length - 1) {
    return null;
  }
  return JSON.stringify({ repo: repo.slice(0, colon), version: repo.slice(colon + 1) });
}

/** Whether `answer` holds the Gateway's error envelope (C-11.1). */
function isEnvelope(answer: Answer): boolean {
  try {
    return typeof at(at(JSON.parse(answer.body) as unknown, "error"), "message") === "string";
  } catch {
    return false;
  }
}

/**
 * Whether the answer to a load never came from the Gateway: no answer
 * (status 0), or one of 500 and above without the Gateway's error
 * envelope, as when Workshop stopped waiting (C-8.4). The load may go on.
 */
export function gaveUp(answer: Answer | undefined): boolean {
  return answer !== undefined && (answer.status === 0 || (answer.status >= 500 && !isEnvelope(answer)));
}

/** What the store needs: the page's own, or a test's. */
export interface LoadsDeps {
  /** Sends a call; the answer as it came (`undefined`: the page may not call). */
  send<M extends Method>(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner); its JSON, or `undefined`. */
  report(answer: Answer | undefined): unknown;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Asks the list and the title bar again; done when the list answered. */
  refreshed(): Promise<void>;
  /** Done when `work` is, or after `ms`, whichever comes first. */
  limit(work: Promise<void>, ms: number): Promise<void>;
  /** Shows a green or red notice, with what it carries. */
  notify(kind: "success" | "error", text: string, extra?: NoticeExtra): void;
  /** What the red notice of `name`'s failed load with `error` carries: the link to its log (decision 538). */
  failedLoad(name: string, error: string): NoticeExtra;
  /** `name` loaded: its own failed-load notice goes (the owner's decision, 2026-12-04). */
  loaded(name: string): void;
}

/** The loads' store. */
export interface LoadsStore extends Watchable<Loads> {
  /** Loads `name`; nothing when a load or unload of it is pending. */
  load(name: string): Promise<void>;
  /** Unloads `name`, or cancels its load; nothing when already asked. */
  unload(name: string): Promise<void>;
  /** Removes `name` (titled `title`) from disk; nothing while anything of it is pending. */
  remove(name: string, title: string): Promise<void>;
}

/** What the store knows of one load while it runs. */
interface Job {
  /** The answer never came: the progress says when the load ends. */
  gaveUp: boolean;
  /** The progress said downloading or loading once. */
  seenActive: boolean;
  /** A progress error was shown (once per load). */
  errorShown: boolean;
  /** Ends the wait for the progress. */
  end(): void;
}

/** A loads store on `deps`. */
export function loadsStore(deps: LoadsDeps): LoadsStore {
  let pending: Record<string, Pending> = {};
  let watching = false;
  const jobs = new Map<string, Job>();
  const followers = new Map<string, Stop>();
  const made = makeStore<Loads>({}, () => {
    watching = true;
    for (const name of jobs.keys()) {
      follow(name);
    }
    return () => {
      watching = false;
      for (const stop of followers.values()) {
        stop();
      }
      followers.clear();
    };
  });
  const put = (name: string, one: Pending | undefined): void => {
    const next = { ...pending };
    if (one === undefined) {
      delete next[name];
    } else {
      next[name] = one;
    }
    pending = next;
    made.set(pending);
  };
  const body = (name: string): string => JSON.stringify({ model: name });
  const refresh = (): Promise<void> => deps.limit(deps.refreshed(), REFRESH_WAIT_MS);

  /** Reads one progress answer for the job of `name`. */
  function progressed(name: string, answer: Answer | undefined): void {
    const job = jobs.get(name);
    if (job === undefined) {
      return;
    }
    const good = answer !== undefined && answer.status >= 200 && answer.status < 300;
    // A refusal is shown once per load, not at every ask (S-20.6); a 401
    // is always read, so the page stops asking (S-20.3).
    const value = good || answer?.status === 401 || !job.errorShown ? deps.report(answer) : undefined;
    if (answer !== undefined && !good) {
      job.errorShown = true;
    }
    const read = readProgress(value);
    const now = pending[name];
    if (read === undefined || now?.kind !== "load") {
      return;
    }
    put(name, { ...now, progress: shownProgress(now.progress, read) });
    job.seenActive ||= ACTIVE.has(read.phase);
    if (!job.gaveUp) {
      return;
    }
    if (read.phase === "ready") {
      if (job.seenActive) {
        deps.loaded(name);
      }
      job.end();
    } else if ((read.phase === "failed" || read.phase === "unloaded") && job.seenActive) {
      if (read.phase === "failed" && read.error !== null) {
        deps.notify("error", read.error, deps.failedLoad(name, read.error));
      }
      job.end();
    }
  }

  function follow(name: string): void {
    if (!watching || followers.has(name)) {
      return;
    }
    const path: PathOf<"GET"> = `/admin/load-progress?model=${encodeURIComponent(name)}`;
    followers.set(
      name,
      deps.every(PROGRESS_EVERY_MS, async () => progressed(name, await deps.send("GET", path, null))),
    );
  }

  const unfollow = (name: string): void => {
    followers.get(name)?.();
    followers.delete(name);
  };

  return {
    ...made.store,
    async load(name) {
      if (pending[name] !== undefined) {
        return;
      }
      put(name, { kind: "load", progress: null, cancelling: false });
      let end = (): void => {};
      const ended = new Promise<void>((done) => {
        end = done;
      });
      jobs.set(name, { gaveUp: false, seenActive: false, errorShown: false, end: () => end() });
      try {
        const sent = deps.send("POST", "/admin/load-model", body(name));
        follow(name);
        const answer = await sent;
        const job = jobs.get(name);
        if (gaveUp(answer) && job !== undefined) {
          // Not an error while the load goes on: its progress tells the end.
          job.gaveUp = true;
          await ended;
        } else {
          // A failed load (S-10.28): its notice links to its log; the
          // reading below then shows the same words only once.
          const refusal = readRefusal(answer);
          if (refusal?.code === "model_load_failed") {
            deps.notify("error", refusal.message, deps.failedLoad(name, refusal.message));
          }
          const evicted = readEvicted(deps.report(answer));
          if (answer !== undefined && answer.status >= 200 && answer.status < 300) {
            deps.loaded(name);
          }
          if (evicted.length > 0) {
            deps.notify("success", `Unloaded ${evicted.join(", ")} to make room.`);
          }
        }
      } finally {
        jobs.delete(name);
        unfollow(name);
        await refresh();
        put(name, undefined);
      }
    },
    async unload(name) {
      const now = pending[name];
      if (now?.kind === "load") {
        if (now.cancelling) {
          return;
        }
        // Cancels the load (S-10.9); the load's own answer or progress ends it.
        put(name, { ...now, cancelling: true });
        deps.report(await deps.send("POST", "/admin/unload-model", body(name)));
        const after = pending[name];
        if (after?.kind === "load") {
          put(name, { ...after, cancelling: false });
        }
        return;
      }
      if (now !== undefined) {
        return;
      }
      put(name, { kind: "unload" });
      try {
        deps.report(await deps.send("POST", "/admin/unload-model", body(name)));
      } finally {
        await refresh();
        put(name, undefined);
      }
    },
    async remove(name, title) {
      if (pending[name] !== undefined) {
        return;
      }
      put(name, { kind: "remove" });
      try {
        // A refusal is shown as S-20.6 says, with S-19.24's message.
        const answer = await deps.send("POST", "/admin/library/remove", body(name));
        const freed = readFreed(deps.report(answer));
        if (answer !== undefined && answer.status >= 200 && answer.status < 300 && freed !== undefined) {
          deps.notify("success", removedText(title, freed));
        }
      } finally {
        await refresh();
        put(name, undefined);
      }
    },
  };
}

/** Done when `work` is, or after `ms`; leaves no timer behind. */
function within(work: Promise<void>, ms: number): Promise<void> {
  return new Promise((done) => {
    const timer = setTimeout(done, ms);
    const finish = (): void => {
      clearTimeout(timer);
      done();
    };
    void work.then(finish, finish);
  });
}

/** The page's loads. */
export const loads: LoadsStore = loadsStore({
  send,
  report,
  every: (intervalMs, task) => every(intervalMs, task),
  async refreshed() {
    askAgain(SYSTEM);
    await library.refresh();
  },
  limit: within,
  notify,
  failedLoad: (name, error) => ({ ...failedLoadExtra(name, error, pageMode()), model: name }),
  loaded: clearLoadFailures,
});
