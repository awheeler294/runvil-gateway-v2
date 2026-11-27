// The Requests tab's controller (S-21.21 to S-21.23; the approved sketch
// sketches/logs.html, decision 538), apart from drawing. Inside Workshop's
// panel it shows only the sketch's one line and asks for nothing: the
// monitor routes answer the sign-in cookie only, and the panel's calls
// arrive with the key (S-21.2, S-20.4). In a browser it reads the monitor
// when the screen opens and every 2 seconds while the page shows (the
// count on the tab stays right on either tab). A row opened is read in
// full, and again while it runs. "Clear finished" asks first, in the
// page's own panel. While the tab shows, the local models are watched: a
// row whose own error is its local model's failed load, that model still
// "failed", links to that model's log (decision 538), and a finished row with no speeds whose model is not a
// local one says its provider gives none. Closing stops every timer.

import type { Mode } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import { type LogTarget, failedLoadTarget, isLoadFailure, linkWords } from "../../services/log-links.ts";
import {
  type Monitor,
  type RequestFull,
  type RequestRow,
  type RowStatus,
  clearQuestion,
  clockText,
  firstLine,
  fromWords,
  numbers,
  readMonitor,
  readRequest,
  secondsText,
  speedText,
  statusWords,
  tokensText,
} from "../../services/requests.ts";
import { PANEL_LINE } from "./controller.ts";

export { PANEL_LINE };
export type { LogTarget };

/** How often the monitor is read again (the sketch). */
export const REFRESH_MS = 2_000;

/** A local model, as the Requests tab needs it. */
export interface LocalModel {
  readonly name: string;
  /** `ready`, `failed`, … (S-10.1). */
  readonly state: string;
  readonly error: string | null;
}

/** What the tab uses: the page's own calls, or a test's. */
export interface RequestsDeps {
  /** `GET /admin/requests`'s JSON; `undefined` when it failed (the reason was shown). */
  list(): Promise<unknown>;
  /** `GET /admin/requests/{id}`'s JSON; `null` when the row is gone (404), `undefined` when it failed. */
  one(id: string): Promise<unknown>;
  /** `DELETE /admin/requests`; whether it was done. */
  clear(): Promise<boolean>;
  /** Runs `task` now and every `ms` while the page shows; gives the stop. */
  every(ms: number, task: () => Promise<void>): Stop;
  /** Tells `watcher` the local models (`null` until known) now and at each change; gives the stop. */
  models(watcher: (now: readonly LocalModel[] | null) => void): Stop;
  /** Opens the log `target` names. */
  openLog(target: LogTarget): void;
}

/** An opened row. */
export interface DetailView {
  /** The row's error, or `null`. */
  readonly error: string | null;
  /** "Open its log" when its local model failed, else `null`. */
  readonly link: string | null;
  /** The prompt, or its preview when the full prompt was let go. */
  readonly prompt: string;
  readonly promptLetGo: boolean;
  readonly reply: string;
  /** A failed row with nothing gathered: "(no reply)". */
  readonly noReply: boolean;
  /** Still running: "still writing". */
  readonly writing: boolean;
  readonly replyCut: boolean;
  readonly numbers: readonly (readonly [string, string])[];
  /** An online model: its provider gives no speeds. */
  readonly online: boolean;
}

/** A row of the table. */
export interface RowView {
  readonly id: string;
  readonly started: string;
  /** The model, or "—". */
  readonly model: string;
  /** The first line of its prompt (decision 538). */
  readonly preview: string;
  readonly route: string;
  readonly from: string;
  readonly status: RowStatus;
  readonly statusWords: string;
  readonly time: string;
  readonly tokens: string;
  readonly speed: string;
  readonly open: boolean;
  /** When open and read. */
  readonly detail: DetailView | null;
}

/** What the tab shows. */
export type RequestsView =
  | { readonly kind: "panel"; readonly line: string }
  | {
      readonly kind: "shown";
      /** Whether the monitor was read once. */
      readonly known: boolean;
      /** The count on the tab; `null` until read. */
      readonly count: number | null;
      readonly status: { readonly words: string; readonly tone: "acc" | "good" | "" };
      /** The loaded model, or `null`. */
      readonly model: string | null;
      /** Its context, "32,768", or `null`. */
      readonly context: string | null;
      readonly queue: { readonly running: number; readonly waiting: number; readonly free: number } | null;
      readonly recording: boolean;
      /** "Clear finished"'s question while asked. */
      readonly question: string | null;
      readonly rows: readonly RowView[];
      /** "No requests recorded yet." when there are none. */
      readonly empty: string | null;
    };

/** The open tab. */
export interface RequestsScreen {
  /** The tab shows (`true`) or not. */
  visible(on: boolean): void;
  /** Opens the row `id`, or closes it when open. */
  open(id: string): void;
  askClear(): void;
  cancelClear(): void;
  /** Clears the finished rows (after the question). */
  clear(): Promise<void>;
  /** Opens the log of the row `id`'s failed model. */
  openLog(id: string): void;
  /** Closes the tab: every timer and watch stops. */
  stop(): void;
}

const STATUS: Record<string, { words: string; tone: "acc" | "good" | "" }> = {
  generating: { words: "Generating", tone: "acc" },
  ready: { words: "Ready", tone: "good" },
};

/** Opens the tab in `mode` on `deps`; `show` is told what to show at each change. */
export function openRequests(mode: Mode, deps: RequestsDeps, show: (view: RequestsView) => void): RequestsScreen {
  if (mode === "panel") {
    show({ kind: "panel", line: PANEL_LINE });
    return {
      visible: () => undefined,
      open: () => undefined,
      askClear: () => undefined,
      cancelClear: () => undefined,
      clear: () => Promise.resolve(),
      openLog: () => undefined,
      stop: () => undefined,
    };
  }
  let alive = true;
  let monitor: Monitor | undefined;
  let opened: string | null = null;
  let detail: RequestFull | null = null;
  let asking = false;
  let models: readonly LocalModel[] | null = null;
  let stopModels: Stop | undefined;

  /** The link of a row whose own error is its local model's failed load, that model still failed. */
  const target = (row: RequestRow): LogTarget | null => {
    const model = models?.find((one) => one.name === row.model);
    if (row.error === null || model === undefined || !isLoadFailure(row.error, model.name)) {
      return null;
    }
    return model.state === "failed" && model.error !== null ? failedLoadTarget(model.name, model.error) : null;
  };

  const detailView = (full: RequestFull): DetailView => {
    const link = target(full);
    const local = models?.some((one) => one.name === full.model) ?? true;
    return {
      error: full.error,
      link: link === null ? null : linkWords(link),
      prompt: full.prompt ?? full.promptPreview,
      promptLetGo: full.prompt === null,
      reply: full.reply,
      noReply: full.status === "error" && full.reply === "",
      writing: full.status === "running",
      replyCut: full.replyTruncated,
      numbers: numbers(full),
      online: !local && full.status === "completed" && full.tokensPerSecond === null,
    };
  };

  const rowView = (row: RequestRow): RowView => ({
    id: row.id,
    started: clockText(row.startedAt),
    model: row.model ?? "—",
    preview: firstLine(row.promptPreview),
    route: row.route,
    from: fromWords(row.withKey),
    status: row.status,
    statusWords: statusWords(row.status),
    time: secondsText(row.durationMs),
    tokens: tokensText(row.promptTokens, row.completionTokens),
    speed: speedText(row.tokensPerSecond),
    open: row.id === opened,
    detail: row.id === opened && detail?.id === row.id ? detailView(detail) : null,
  });

  const draw = (): void => {
    if (!alive) {
      return;
    }
    const rows = monitor?.rows ?? [];
    const finished = rows.filter((row) => row.status !== "running").length;
    const queue = monitor?.queue ?? null;
    const context = monitor?.contextLength ?? null;
    show({
      kind: "shown",
      known: monitor !== undefined,
      count: monitor === undefined ? null : rows.length,
      status: STATUS[monitor?.status ?? ""] ?? { words: "Idle", tone: "" },
      model: monitor?.activeModel ?? null,
      context: context === null ? null : context.toLocaleString("en-US"),
      queue: queue === null ? null : { running: queue.active, waiting: queue.queued, free: queue.free },
      recording: monitor?.enabled ?? true,
      question: asking ? clearQuestion(finished) : null,
      rows: rows.map(rowView),
      empty: monitor !== undefined && rows.length === 0 ? "No requests recorded yet." : null,
    });
  };

  /** Reads the open row `id` in full. */
  const readOne = async (id: string): Promise<void> => {
    const answer = await deps.one(id);
    if (!alive || opened !== id) {
      return;
    }
    if (answer === null) {
      opened = null;
      detail = null;
    } else {
      detail = readRequest(answer) ?? detail;
    }
    draw();
  };

  /** Reads the monitor, and the open row again while it runs or changed. */
  const tick = async (): Promise<void> => {
    const read = readMonitor(await deps.list());
    if (!alive || read === undefined) {
      return;
    }
    monitor = read;
    const row = opened === null ? undefined : read.rows.find((one) => one.id === opened);
    if (opened !== null && row === undefined) {
      opened = null;
      detail = null;
    }
    draw();
    if (row !== undefined && (detail?.id !== row.id || detail.status === "running" || detail.status !== row.status)) {
      await readOne(row.id);
    }
  };

  const stopTimer = deps.every(REFRESH_MS, tick);

  return {
    visible(on) {
      if (!alive) {
        return;
      }
      if (on && stopModels === undefined) {
        stopModels = deps.models((now) => {
          models = now;
          draw();
        });
      } else if (!on) {
        stopModels?.();
        stopModels = undefined;
        models = null;
      }
    },
    open(id) {
      if (!alive) {
        return;
      }
      if (opened === id) {
        opened = null;
        detail = null;
        draw();
        return;
      }
      opened = id;
      detail = null;
      draw();
      void readOne(id);
    },
    askClear() {
      asking = true;
      draw();
    },
    cancelClear() {
      asking = false;
      draw();
    },
    async clear() {
      if (!alive) {
        return;
      }
      asking = false;
      draw();
      if (await deps.clear()) {
        await tick();
      }
    },
    openLog(id) {
      const row = monitor?.rows.find((one) => one.id === id);
      const link = row === undefined ? null : target(row);
      if (link !== null) {
        deps.openLog(link);
      }
    },
    stop() {
      alive = false;
      stopTimer();
      stopModels?.();
      stopModels = undefined;
    },
  };
}
