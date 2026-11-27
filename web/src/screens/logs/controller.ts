// The Logs screen's controller (S-20.36; S-21.5 to S-21.10; the approved
// sketch sketches/logs.html, decisions 538, 575 and 578), apart from
// drawing. Inside Workshop's panel it shows only the sketch's one line and
// asks for nothing: the log routes answer the sign-in cookie only, and the
// panel's calls arrive with the key (S-21.2, S-20.4). In a browser it reads
// the list of logs and the default log when opened, and the list again with
// each log chosen; a chosen log is read from its end. Follow reads the
// chosen log again every 2 seconds from the last read's cursor (starting
// once the chosen log's first read is in), adding only
// the new lines, with a divider when the log started again or lines were
// skipped (decision 578); the newest 5,000 lines are kept. Export logs
// fetches the Gateway's ZIP and saves it with the name the Gateway gives
// (decision 575), or shows the Gateway's message. Closing the screen stops
// the Follow timer (OVERNIGHT-DECISIONS.md, entry 3). A link from an error
// (decision 538, services/log-links.ts) opens its log instead of the
// default, with Follow off and the lines the error quotes marked.

import type { FileAnswer, PathOf } from "../../core/api.ts";
import type { Mode } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import {
  type LineKind,
  type LogLines,
  type LogSource,
  type LogSources,
  SKIPPED,
  dividerFor,
  lineKind,
  logAddress,
  readLog,
  readSources,
  sizeText,
  whenText,
} from "../../services/logs.ts";
import { type LogTarget, chooseSource } from "../../services/log-links.ts";
import type { Status } from "../../types/api.ts";

/** The one line shown inside Workshop's panel (S-20.36; the sketch's words). */
export const PANEL_LINE = "Logs and requests can only be read with the page opened in a browser: open Settings from the tray.";

/** How often Follow reads again (the sketch). */
export const FOLLOW_MS = 2_000;

/** The most lines kept on the screen; older ones go from the top. */
export const MAX_LINES = 5_000;

/** The file name used when the Gateway names none. */
const FALLBACK_NAME = "runvil-gateway-logs.zip";

/** What the screen uses: the page's own calls, or a test's. */
export interface LogsDeps {
  /** `GET /admin/logs/sources`'s JSON; `undefined` when it failed (the reason was shown). */
  sources(): Promise<unknown>;
  /** `GET address`'s JSON; `undefined` when it failed (the reason was shown). */
  read(address: PathOf<"GET">): Promise<unknown>;
  /** `GET /admin/logs/export` in a browser. */
  exportLogs(): Promise<FileAnswer | undefined>;
  /** Saves `file` as `name` through the browser. */
  save(file: Blob, name: string): void;
  /** Runs `task` now and every `ms` while the page shows; gives the stop. */
  every(ms: number, task: () => Promise<void>): Stop;
  /** The time now, for "Yesterday 18:40". */
  now(): Date;
}

/** A line shown: its number on the screen, its text and its colour. */
export interface ShownLine {
  readonly n: number;
  readonly text: string;
  readonly kind: LineKind;
  /** One of the lines the error that linked here quotes (decision 538). */
  readonly marked: boolean;
}

/** A divider shown before the line numbered `before`. */
export interface Divider {
  readonly before: number;
  readonly text: string;
}

/** A log in the list. */
export interface ListedLog {
  readonly id: string;
  readonly label: string;
  /** "180 KB · 14:22". */
  readonly meta: string;
  /** "running" or "this run" for a log written now, else `null`. */
  readonly running: string | null;
  /** Whether it is the chosen one. */
  readonly on: boolean;
}

/** A group of the list. */
export interface ListGroup {
  readonly heading: string;
  readonly sources: readonly ListedLog[];
}

/** What the screen shows. */
export type LogsView =
  | { readonly kind: "panel"; readonly line: string }
  | {
      readonly kind: "shown";
      readonly groups: readonly ListGroup[];
      /** The logs folder; "" until the list is read. */
      readonly dir: string;
      /** The chosen log's full path, when known. */
      readonly path: string | null;
      readonly status: Status | "waiting";
      /** For an empty or unreadable log: what to say. */
      readonly message: string | null;
      readonly lines: readonly ShownLine[];
      readonly dividers: readonly Divider[];
      /** The "Earlier lines are not shown" note, or `null`. */
      readonly earlier: string | null;
      readonly follow: boolean;
      /** Whether Follow is on and something writes to the chosen log. */
      readonly following: boolean;
      readonly footer: string;
      readonly exporting: boolean;
      readonly exportNote: { readonly ok: boolean; readonly text: string } | null;
      /** Grows each time the view should go to the first marked line, else the end (a log chosen). */
      readonly bottom: number;
    };

/** The open screen. */
export interface LogsScreen {
  /** Chooses the log `id`. */
  choose(id: string): void;
  /** Turns Follow on or off. */
  follow(): void;
  /** Export logs. */
  exportLogs(): Promise<void>;
  /** Closes the export's note. */
  closeExportNote(): void;
  /** Opens the log a link from an error names (decision 538). */
  open(target: LogTarget): void;
  /** Closes the screen: the Follow timer stops. */
  stop(): void;
}

/** The two groups of the list (the sketch). */
const GROUPS: readonly [string, LogSource["family"]][] = [
  ["Model servers (newest first)", "llama-server"],
  ["The Gateway (this run, then earlier runs)", "gateway"],
];

/** The footer's words. */
function footer(follow: boolean, current: boolean): string {
  if (!follow) {
    return "Follow is off: this is the log as it was when you opened it.";
  }
  return current ? "Following: new lines appear as they are written." : "Following, but nothing writes to this log any more.";
}

/**
 * Opens the screen in `mode` on `deps`, on the log `first` names when a
 * link opened it; `show` is told what to show at each change.
 */
export function openLogs(mode: Mode, deps: LogsDeps, show: (view: LogsView) => void, first: LogTarget | null = null): LogsScreen {
  if (mode === "panel") {
    show({ kind: "panel", line: PANEL_LINE });
    return {
      choose: () => undefined,
      follow: () => undefined,
      exportLogs: () => Promise.resolve(),
      closeExportNote: () => undefined,
      open: () => undefined,
      stop: () => undefined,
    };
  }
  let open = true;
  let list: LogSources | undefined;
  let chosen: string | null = null;
  // Each choice is a generation: answers for an older one are dropped.
  let generation = 0;
  let status: Status | "waiting" = "waiting";
  let message: string | null = null;
  let path: string | null = null;
  let lines: ShownLine[] = [];
  let dividers: Divider[] = [];
  let next = 1;
  let cursor: string | null = null;
  let truncatedHead = false;
  let follow = false;
  let stopFollow: Stop | undefined;
  // Whether the chosen log's first read is in: Follow reads only after it.
  let ready = false;
  let exporting = false;
  let exportNote: { ok: boolean; text: string } | null = null;
  let bottom = 0;
  // The lines the linking error quotes, trimmed.
  let marked: ReadonlySet<string> = new Set();

  const source = (): LogSource | undefined => list?.sources.find((one) => one.id === chosen);

  const draw = (): void => {
    if (!open) {
      return;
    }
    const now = deps.now();
    const groups = GROUPS.map(([heading, family]) => ({
      heading,
      sources: (list?.sources ?? [])
        .filter((one) => one.family === family)
        .map((one) => ({
          id: one.id,
          label: one.label,
          meta: `${sizeText(one.size)} · ${whenText(one.modified, now)}`,
          running: one.current ? (family === "gateway" ? "this run" : "running") : null,
          on: one.id === chosen,
        })),
    })).filter((group) => group.sources.length > 0);
    const current = source()?.current ?? false;
    const cut = truncatedHead && lines.length > 0;
    show({
      kind: "shown",
      groups,
      dir: list?.dir ?? "",
      path: source()?.path ?? path,
      status,
      message,
      lines,
      dividers,
      earlier: cut ? `Earlier lines are not shown: this is the end of the log (its last ${lines.length.toLocaleString("en-US")} lines). Export logs saves more.` : null,
      follow,
      following: follow && current,
      footer: footer(follow, current),
      exporting,
      exportNote,
      bottom,
    });
  };

  /** Adds `added` at the end, with `divider` before them; keeps the newest [`MAX_LINES`]. */
  const append = (added: readonly string[], divider: string | null): void => {
    const family = source()?.family ?? "gateway";
    if (divider !== null && added.length > 0) {
      dividers.push({ before: next, text: divider });
    }
    for (const text of added) {
      lines.push({ n: next, text, kind: lineKind(family, text), marked: marked.has(text.trim()) });
      next += 1;
    }
    if (lines.length > MAX_LINES) {
      lines = lines.slice(lines.length - MAX_LINES);
      truncatedHead = true;
      const first = lines[0]?.n ?? next;
      dividers = dividers.filter((one) => one.before > first);
    }
  };

  /** Takes a read of the generation `mine`: afresh, or following on. */
  const took = (mine: number, read: LogLines | undefined, fresh: boolean): void => {
    if (mine !== generation || read === undefined) {
      return;
    }
    status = read.status;
    path = read.path ?? path;
    message = read.status === "empty" ? (read.reason ?? "This log is empty.") : read.status === "unreadable" ? (read.reason ?? "This log could not be read.") : null;
    cursor = read.cursor ?? cursor;
    if (fresh) {
      lines = [];
      dividers = [];
      next = 1;
      truncatedHead = read.truncatedHead;
      append(read.lines, null);
    } else {
      const family = source()?.family ?? "gateway";
      const started = dividerFor(family, source()?.label ?? "", read.reset);
      if (read.dropped > 0 && read.lines.length > 0) {
        dividers.push({ before: next, text: SKIPPED });
      }
      append(read.lines, started);
    }
    draw();
  };

  /** A Follow read of the chosen log, from the last cursor. */
  const followRead = async (): Promise<void> => {
    const mine = generation;
    const answer = await deps.read(logAddress(chosen, cursor));
    took(mine, readLog(answer), cursor === null);
  };

  const startFollow = (): void => {
    stopFollow?.();
    stopFollow = deps.every(FOLLOW_MS, followRead);
  };

  /**
   * Reads the list, then the log `id` (the default when `null`), or the
   * one `target` names, from its end.
   */
  const load = async (id: string | null, target: LogTarget | null = null): Promise<void> => {
    generation += 1;
    const mine = generation;
    stopFollow?.();
    stopFollow = undefined;
    chosen = id;
    marked = new Set();
    if (target !== null) {
      follow = false;
    }
    ready = false;
    cursor = null;
    status = "waiting";
    message = null;
    lines = [];
    dividers = [];
    truncatedHead = false;
    bottom += 1;
    draw();
    const listed = readSources(await deps.sources());
    if (mine !== generation || !open) {
      return;
    }
    if (listed !== undefined) {
      list = listed;
      if (target !== null) {
        const pick = chooseSource(listed.sources, target);
        chosen = pick.id;
        marked = new Set(pick.marked.map((line) => line.trim()));
      }
      chosen ??= listed.defaultId;
    }
    path = source()?.path ?? null;
    draw();
    const answer = await deps.read(logAddress(chosen, null));
    took(mine, readLog(answer), true);
    if (mine === generation && open) {
      ready = true;
      if (follow) {
        startFollow();
      }
    }
  };

  void load(null, first);

  return {
    choose(id) {
      if (open) {
        void load(id);
      }
    },
    follow() {
      if (!open) {
        return;
      }
      follow = !follow;
      if (follow) {
        bottom += 1;
        // While the first read is still out, it starts Follow when it comes in.
        if (ready) {
          startFollow();
        }
      } else {
        stopFollow?.();
        stopFollow = undefined;
      }
      draw();
    },
    async exportLogs() {
      if (!open || exporting) {
        return;
      }
      exporting = true;
      exportNote = null;
      draw();
      const got = await deps.exportLogs();
      exporting = false;
      if (got !== undefined && "file" in got) {
        const name = got.name ?? FALLBACK_NAME;
        deps.save(got.file, name);
        const count = list?.sources.length ?? 0;
        exportNote = { ok: true, text: `Saved ${name} (${count} log${count === 1 ? "" : "s"}) to your Downloads folder.` };
      } else if (got !== undefined) {
        exportNote = { ok: false, text: got.words };
      }
      draw();
    },
    closeExportNote() {
      exportNote = null;
      draw();
    },
    open(target) {
      if (open) {
        void load(null, target);
      }
    },
    stop() {
      open = false;
      stopFollow?.();
      stopFollow = undefined;
    },
  };
}
