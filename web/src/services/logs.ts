// The log routes as the Logs screen reads them (S-20.36; S-21.5 to S-21.9;
// the approved sketch sketches/logs.html, decision 538): the list of logs
// and a read, each checked field by field; the address of a read; each
// line's colour; sizes and local times as the sketch writes them; the
// Gateway's `<redacted>` split out for its chip; the dividers' words. The
// Gateway hides keys before a line leaves it (S-21.8, S-21.11 to S-21.13),
// so nothing here un-hides or hides anything. Plain functions: the screen
// makes the calls.

import type { PathOf } from "../core/api.ts";
import type { Family, Listed, LogRead, Reset, Source2, Status } from "../types/api.ts";

/** One log the Gateway lists (S-21.5). */
export interface LogSource {
  readonly id: string;
  readonly family: Family;
  /** Its file name. */
  readonly label: string;
  /** Its full path. */
  readonly path: string;
  /** Its size, in bytes. */
  readonly size: number;
  /** When it last changed, in seconds since 1970. */
  readonly modified: number;
  /** Whether a running model server writes it, or it is this run's `gateway.log`. */
  readonly current: boolean;
}

/** The list (S-21.5). */
export interface LogSources {
  readonly sources: readonly LogSource[];
  /** The log shown first; `null` when there is none. */
  readonly defaultId: string | null;
  /** The logs folder. */
  readonly dir: string;
}

/** A read (S-21.6, S-21.7). */
export interface LogLines {
  readonly status: Status;
  /** Why it is empty or unreadable, when the Gateway says. */
  readonly reason: string | null;
  readonly path: string | null;
  readonly lines: readonly string[];
  /** For the next read (Follow). */
  readonly cursor: string | null;
  /** Why the lines start afresh; `null` when they follow the last read. */
  readonly reset: Reset | null;
  /** Bytes added since the last read that were skipped (S-21.7). */
  readonly dropped: number;
  /** Whether lines before these were left out. */
  readonly truncatedHead: boolean;
}

/** A line's colour: errors red, warnings amber, debug dim, the command line blue. */
export type LineKind = "err" | "warn" | "dbg" | "cmd" | "";

const FAMILIES: readonly string[] = ["llama-server", "gateway"] satisfies Family[];
const STATUSES: readonly string[] = ["ok", "empty", "unreadable"] satisfies Status[];
const RESETS: readonly string[] = ["initial", "cursor_stale", "rotated", "truncated"] satisfies Reset[];

/** `value`'s own field `key`, if `value` is an object. */
function own<T extends object>(value: unknown, key: keyof T & string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>)[key] : undefined;
}

/** A whole number that is not negative, or `undefined`. */
function count(value: unknown): number | undefined {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : undefined;
}

/** One listed log, or `undefined` when a field is missing or wrong. */
function readSource(value: unknown): LogSource | undefined {
  const id = own<Source2>(value, "id");
  const family = own<Source2>(value, "family");
  const label = own<Source2>(value, "label");
  const path = own<Source2>(value, "path");
  const size = count(own<Source2>(value, "size_bytes"));
  const modified = count(own<Source2>(value, "modified_at"));
  const current = own<Source2>(value, "is_current");
  if (
    typeof id !== "string" ||
    typeof family !== "string" ||
    !FAMILIES.includes(family) ||
    typeof label !== "string" ||
    typeof path !== "string" ||
    size === undefined ||
    modified === undefined ||
    typeof current !== "boolean"
  ) {
    return undefined;
  }
  return { id, family: family as Family, label, path, size, modified, current };
}

/** `GET /admin/logs/sources`'s answer; a log with a bad field is left out. */
export function readSources(value: unknown): LogSources | undefined {
  const sources = own<Listed>(value, "sources");
  const defaultId = own<Listed>(value, "default_source_id");
  const dir = own<Listed>(value, "log_dir");
  if (!Array.isArray(sources) || (defaultId !== null && typeof defaultId !== "string") || typeof dir !== "string") {
    return undefined;
  }
  const read = sources.map(readSource).filter((source): source is LogSource => source !== undefined);
  return { sources: read, defaultId, dir };
}

/** `GET /admin/logs`'s answer. */
export function readLog(value: unknown): LogLines | undefined {
  const status = own<LogRead>(value, "status");
  const reason = own<LogRead>(value, "reason");
  const path = own<LogRead>(value, "path");
  const lines = own<LogRead>(value, "lines");
  const cursor = own<LogRead>(value, "cursor");
  const reset = own<LogRead>(value, "reset");
  const resetReason = own<LogRead>(value, "reset_reason");
  const dropped = count(own<LogRead>(value, "dropped_bytes"));
  const truncatedHead = own<LogRead>(value, "truncated_head");
  const text = (field: unknown): field is string | null => field === null || typeof field === "string";
  if (
    typeof status !== "string" ||
    !STATUSES.includes(status) ||
    !text(reason) ||
    !text(path) ||
    !text(cursor) ||
    !Array.isArray(lines) ||
    !lines.every((line) => typeof line === "string") ||
    typeof reset !== "boolean" ||
    dropped === undefined ||
    typeof truncatedHead !== "boolean"
  ) {
    return undefined;
  }
  const why = reset && typeof resetReason === "string" && RESETS.includes(resetReason) ? (resetReason as Reset) : null;
  return {
    status: status as Status,
    reason,
    path,
    lines: lines as string[],
    cursor,
    reset: reset ? (why ?? "initial") : null,
    dropped,
    truncatedHead,
  };
}

/** The address that reads `source` (the default when `null`), from `cursor` when following. */
export function logAddress(source: string | null, cursor: string | null): PathOf<"GET"> {
  const query = new URLSearchParams();
  if (source !== null) {
    query.set("source", source);
  }
  if (cursor !== null) {
    query.set("cursor", cursor);
  }
  const text = query.toString();
  return text === "" ? "/admin/logs" : `/admin/logs?${text}`;
}

/** The Gateway's own line: a time, then its level. */
const GATEWAY_LEVEL = /^\S+\s+(ERROR|WARN|INFO|DEBUG|TRACE)\b/;

/** Words in a model server's line that say something failed. */
const FAILED = /fail|error|out of memory|exiting/i;

/** Words in a model server's line that warn. */
const WARNING = /\bwarn(ing)?\b/i;

/** The colour of `text`, a line of a log of `family`. */
export function lineKind(family: Family, text: string): LineKind {
  if (family === "gateway") {
    const level = GATEWAY_LEVEL.exec(text)?.[1];
    if (level === "ERROR") {
      return "err";
    }
    if (level === "WARN") {
      return "warn";
    }
    return level === "DEBUG" || level === "TRACE" ? "dbg" : "";
  }
  if (text.startsWith("#")) {
    return "cmd";
  }
  if (FAILED.test(text)) {
    return "err";
  }
  return WARNING.test(text) ? "warn" : "";
}

/** A size as the sketch writes it: "180 KB", or "empty". */
export function sizeText(bytes: number): string {
  return bytes === 0 ? "empty" : `${Math.round(bytes / 1024).toLocaleString("en-US")} KB`;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** Two digits. */
function two(value: number): string {
  return String(value).padStart(2, "0");
}

/** Whether `a` and `b` fall on the same local day. */
function sameDay(a: Date, b: Date): boolean {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/**
 * When a log changed, in local time, as the sketch writes it: "14:22"
 * today, "Yesterday 18:40", "25 Nov 08:55" this year, else with the year.
 */
export function whenText(seconds: number, now: Date): string {
  const at = new Date(seconds * 1000);
  const time = `${two(at.getHours())}:${two(at.getMinutes())}`;
  if (sameDay(at, now)) {
    return time;
  }
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  if (sameDay(at, yesterday)) {
    return `Yesterday ${time}`;
  }
  const year = at.getFullYear() === now.getFullYear() ? "" : ` ${at.getFullYear()}`;
  return `${at.getDate()} ${MONTHS[at.getMonth()] ?? ""}${year} ${time}`;
}

/** What the Gateway writes for a hidden key (S-21.11). */
const REDACTED = "<redacted>";

/** `text` in pieces: the text between hidden keys, and `null` where each hidden key was. */
export function redactedParts(text: string): (string | null)[] {
  const parts: (string | null)[] = [];
  text.split(REDACTED).forEach((piece, index) => {
    if (index > 0) {
      parts.push(null);
    }
    if (piece !== "") {
      parts.push(piece);
    }
  });
  return parts;
}

/** The divider when a followed log started again (the sketch). */
export const STARTED_AGAIN = "This log started again here.";

/** The divider when a follow read skipped lines (decision 578). */
export const SKIPPED = "Some lines were skipped";

/**
 * The divider for a follow read that started afresh with `reset`, in the
 * log `label` of `family`; `null` for the first read.
 */
export function dividerFor(family: Family, label: string, reset: Reset | null): string | null {
  if (reset === null || reset === "initial") {
    return null;
  }
  if (family === "gateway" && label === "gateway.log" && reset === "rotated") {
    return "The Gateway started again, so a new gateway.log began here (the earlier lines are now in gateway.log.1).";
  }
  return STARTED_AGAIN;
}
