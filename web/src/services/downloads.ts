// The downloads (S-20.8, S-20.18), from `GET /admin/downloads` (S-18.16): one
// store the title bar's downloads bar and Discover share. It asks every
// second while a row runs, else every 5 seconds, only while the page is
// showing (WHAT-TO-STEAL-CHECK.md item 8), and only while someone watches
// or a row runs: a running download is followed on every screen, in both
// modes, until it ends. When a job this page saw running ends, a notice
// says it finished, failed (with its error) or was cancelled, once, and the
// list and the title bar are asked again. It
// starts downloads (`POST /admin/downloads`, S-18.15) and cancels them
// (`DELETE /admin/downloads/{id}`, S-18.17).

import type { Answer } from "../core/bridge.ts";
import type { Method } from "../types/routes.ts";
import type { PathOf } from "../core/api.ts";
import { announce, report, send } from "../core/api.ts";
import { SYSTEM } from "../core/hardware.ts";
import { notify } from "../core/notices.ts";
import { askAgain, every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import { library } from "./library.ts";

/** The route (S-18.16). */
export const DOWNLOADS = "/admin/downloads";

/** How often the list is asked while a row runs, and otherwise (S-20.8). */
export const RUNNING_EVERY_MS = 1_000;
export const IDLE_EVERY_MS = 5_000;

/** One row of the list, as the page uses it. */
export interface DownloadRow {
  /** The job's number; `null` for a load's row. */
  readonly id: number | null;
  /** `org/repo:QUANT`. */
  readonly source: string;
  /** `running`, `done`, `failed` or `cancelled`. */
  readonly status: string;
  readonly error: string | null;
  /** From 0 to 1, or `null` while not known. */
  readonly fraction: number | null;
  readonly model: string | null;
  /** `download` or `load`. */
  readonly startedBy: string;
}

/** The list, the sources (lower case) whose start was sent and not yet answered, and the jobs whose cancel was sent and the list not yet asked again. */
export interface Downloads {
  readonly known: boolean;
  readonly rows: readonly DownloadRow[];
  readonly starting: readonly string[];
  readonly cancelling: readonly number[];
}

/** `value[key]` when `value` is an object. */
function at(value: unknown, key: string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>)[key] : undefined;
}

/** `value` when it is text, else `fallback`. */
function text<T>(value: unknown, fallback: T): string | T {
  return typeof value === "string" ? value : fallback;
}

/** One row, or `undefined` without a source. */
function readRow(value: unknown): DownloadRow | undefined {
  const source = at(value, "source");
  if (typeof source !== "string" || source === "") {
    return undefined;
  }
  const id = at(value, "id");
  const fraction = at(value, "fraction");
  return {
    id: typeof id === "number" && Number.isInteger(id) && id >= 0 ? id : null,
    source,
    status: text(at(value, "status"), ""),
    error: text(at(value, "error"), null),
    fraction: typeof fraction === "number" && Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : null,
    model: text(at(value, "model"), null),
    startedBy: text(at(value, "started_by"), "download"),
  };
}

/** The rows of a `GET /admin/downloads` answer; `undefined` without a `downloads` list. */
export function readDownloads(value: unknown): DownloadRow[] | undefined {
  const rows = at(value, "downloads");
  return Array.isArray(rows) ? rows.map(readRow).filter((row) => row !== undefined) : undefined;
}

/** Whether the list is due to be asked `sinceMs` after the last ask. */
export function dueToAsk(rows: readonly DownloadRow[], sinceMs: number): boolean {
  return sinceMs >= (rows.some((row) => row.status === "running") ? RUNNING_EVERY_MS : IDLE_EVERY_MS);
}

/** A fraction as a whole percentage, rounded down (0 while not known). */
export function percentOf(fraction: number | null): number {
  return fraction === null ? 0 : Math.floor(Math.min(1, Math.max(0, fraction)) * 100);
}

/** The longest name the bar shows whole. */
export const NAME_MAX = 26;

/** The title bar's bar (S-20.8): the name (cut, whole on hover) and the average percentage; `null` when none runs. */
export function rollup(rows: readonly DownloadRow[]): { label: string; whole: string | null; percent: number } | null {
  const running = rows.filter((row) => row.status === "running");
  const first = running[0];
  if (first === undefined) {
    return null;
  }
  const average = running.reduce((sum, row) => sum + (row.fraction ?? 0), 0) / running.length;
  if (running.length > 1) {
    return { label: `${running.length} downloads`, whole: null, percent: percentOf(average) };
  }
  const characters = Array.from(first.source);
  return characters.length > NAME_MAX
    ? { label: `${characters.slice(0, NAME_MAX).join("")}…`, whole: first.source, percent: percentOf(average) }
    : { label: first.source, whole: null, percent: percentOf(average) };
}

/** The running row of `source` (letter case ignored), if any. */
export function runningFor(rows: readonly DownloadRow[], source: string): DownloadRow | undefined {
  const wanted = source.toLowerCase();
  return rows.find((row) => row.status === "running" && row.source.toLowerCase() === wanted);
}

/** A notice to show. */
export interface DownloadNotice {
  readonly kind: "success" | "error";
  readonly text: string;
}

/**
 * The notices for the jobs in `seen` (seen running, or started here) that
 * `rows` show ended, and the jobs to keep watching. A job no longer listed
 * is forgotten (jobs are numbered afresh when the Gateway restarts), so no
 * notice ever comes for an old job.
 */
export function endings(seen: ReadonlySet<number>, rows: readonly DownloadRow[]): { notices: DownloadNotice[]; seen: Set<number> } {
  const listed = new Set(rows.map((row) => row.id));
  const next = new Set([...seen].filter((id) => listed.has(id)));
  const notices: DownloadNotice[] = [];
  for (const row of rows) {
    if (row.id === null) {
      continue;
    }
    if (row.status === "running") {
      next.add(row.id);
    } else if (next.delete(row.id)) {
      if (row.status === "done") {
        notices.push({ kind: "success", text: `Download finished: ${row.source}` });
      } else if (row.status === "cancelled") {
        notices.push({ kind: "error", text: "Download cancelled" });
      } else {
        notices.push({ kind: "error", text: `Download failed: ${row.error ?? row.source}` });
      }
    }
  }
  return { notices, seen: next };
}

/** What the store needs: the page's own, or a test's. */
export interface DownloadsDeps {
  send<M extends Method>(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner); its JSON, or `undefined`. */
  report(answer: Answer | undefined): unknown;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Milliseconds, for the asking pace. */
  now(): number;
  notify(kind: "success" | "error", text: string): void;
  /** Asks the list and the title bar again after a job ended (S-20.8, S-20.18). */
  ended(): void;
  /** Tells Workshop's panel an action (S-20.4); nothing in a browser. */
  announce(action: string): void;
}

/** The downloads' store. */
export interface DownloadsStore extends Watchable<Downloads> {
  /** Starts a download of `source` (`org/repo:QUANT`); nothing while one of it starts or runs. */
  start(source: string): Promise<void>;
  /** Cancels job `id`. */
  cancel(id: number): Promise<void>;
}

/** A downloads store on `deps`. */
export function downloadsStore(deps: DownloadsDeps): DownloadsStore {
  let seen = new Set<number>();
  let lastAsked = Number.NEGATIVE_INFINITY;
  let asked = 0;
  let used = 0;
  // Held while a row runs, so the list is followed with no screen watching.
  let following: Stop | undefined;
  const made = makeStore<Downloads>({ known: false, rows: [], starting: [], cancelling: [] }, () =>
    deps.every(RUNNING_EVERY_MS, async () => {
      if (dueToAsk(made.store.now().rows, deps.now() - lastAsked)) {
        await ask();
      }
    }),
  );
  const change = (next: Partial<Downloads>): void => made.set({ ...made.store.now(), ...next });

  async function ask(): Promise<void> {
    lastAsked = deps.now();
    asked += 1;
    const mine = asked;
    const value = deps.report(await deps.send("GET", DOWNLOADS, null));
    if (value === undefined || mine < used) {
      return;
    }
    const rows = readDownloads(value);
    if (rows === undefined) {
      return;
    }
    used = mine;
    const ended = endings(seen, rows);
    seen = ended.seen;
    for (const notice of ended.notices) {
      deps.notify(notice.kind, notice.text);
    }
    change({ known: true, rows });
    const runs = rows.some((row) => row.status === "running");
    if (runs && following === undefined) {
      following = made.store.watch(() => undefined);
    } else if (!runs && following !== undefined) {
      const stop = following;
      following = undefined;
      stop();
    }
    if (ended.notices.length > 0) {
      deps.ended();
    }
  }

  return {
    ...made.store,
    async start(source) {
      const key = source.toLowerCase();
      const now = made.store.now();
      if (now.starting.includes(key) || runningFor(now.rows, source) !== undefined) {
        return;
      }
      change({ starting: [...now.starting, key] });
      try {
        const answer = await deps.send("POST", DOWNLOADS, JSON.stringify({ source }));
        const job = deps.report(answer);
        const id = at(job, "id");
        if (answer !== undefined && (answer.status === 200 || answer.status === 202)) {
          if (typeof id === "number" && Number.isInteger(id)) {
            seen.add(id);
          }
          deps.announce("download-started");
        }
        await ask();
      } finally {
        change({ starting: made.store.now().starting.filter((one) => one !== key) });
      }
    },
    async cancel(id) {
      if (made.store.now().cancelling.includes(id)) {
        return;
      }
      change({ cancelling: [...made.store.now().cancelling, id] });
      try {
        deps.report(await deps.send("DELETE", `${DOWNLOADS}/${id}`, null));
        await ask();
      } finally {
        change({ cancelling: made.store.now().cancelling.filter((one) => one !== id) });
      }
    },
  };
}

/** The page's downloads. */
export const downloads: DownloadsStore = downloadsStore({
  send,
  report,
  every: (intervalMs, task) => every(intervalMs, task, DOWNLOADS),
  now: () => Date.now(),
  notify,
  ended() {
    askAgain(SYSTEM);
    void library.refresh();
  },
  announce,
});
