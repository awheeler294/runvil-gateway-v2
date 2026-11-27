// The request monitor as the Logs screen's Requests tab reads it (S-21.15,
// S-21.21, S-21.22; the approved sketch sketches/logs.html, decision 538):
// `GET /admin/requests` and `GET /admin/requests/{id}` checked field by
// field (a row with a bad field is left out), the first line of each
// prompt for the list, and the sketch's words and numbers. Prompts and
// replies stay text: the screen sets them as text, never as markup. Plain
// functions: the screen makes the calls.

import type { PathOf } from "../core/api.ts";
import type { Entry, Full, Listed2, Queue, Status2 } from "../types/api.ts";

/** A row's status (S-21.19). */
export type RowStatus = Status2;

/** One row (S-21.15), without its full prompt and reply. */
export interface RequestRow {
  readonly id: string;
  readonly route: string;
  readonly model: string | null;
  readonly withKey: boolean;
  readonly status: RowStatus;
  /** Seconds since 1970. */
  readonly startedAt: number;
  readonly durationMs: number;
  readonly promptPreview: string;
  readonly promptTruncated: boolean;
  readonly replyTruncated: boolean;
  readonly promptTokens: number | null;
  readonly completionTokens: number | null;
  readonly totalTokens: number | null;
  readonly tokensPerSecond: number | null;
  readonly promptTokensPerSecond: number | null;
  readonly decodeMs: number | null;
  readonly firstTokenMs: number | null;
  readonly stopReason: string | null;
  readonly error: string | null;
}

/** One row in full (S-21.22). */
export interface RequestFull extends RequestRow {
  readonly reply: string;
  /** `null` when the full prompt was let go (S-21.20). */
  readonly prompt: string | null;
}

/** The monitor (S-21.21). */
export interface Monitor {
  /** `generating`, `ready` or `idle`. */
  readonly status: string;
  readonly activeModel: string | null;
  readonly contextLength: number | null;
  readonly queue: Queue | null;
  /** `[server] request_monitor`. */
  readonly enabled: boolean;
  readonly rows: readonly RequestRow[];
}

const STATUSES: readonly string[] = ["running", "completed", "error", "cancelled"] satisfies Status2[];

/** `value`'s own field `key`, if `value` is an object. */
function own<T extends object>(value: unknown, key: keyof T & string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>)[key] : undefined;
}

/** A finite number that is not negative, `null`, or `undefined` when neither. */
function amount(value: unknown): number | null | undefined {
  if (value === null) {
    return null;
  }
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
}

/** Text, `null`, or `undefined` when neither. */
function textOrNull(value: unknown): string | null | undefined {
  return value === null || typeof value === "string" ? value : undefined;
}

/** One row, or `undefined` when a field is missing or wrong. */
function readRow(value: unknown): RequestRow | undefined {
  const id = own<Entry>(value, "id");
  const route = own<Entry>(value, "route");
  const model = textOrNull(own<Entry>(value, "model"));
  const withKey = own<Entry>(value, "with_key");
  const status = own<Entry>(value, "status");
  const startedAt = amount(own<Entry>(value, "started_at"));
  const durationMs = amount(own<Entry>(value, "duration_ms"));
  const promptPreview = own<Entry>(value, "prompt_preview");
  const promptTruncated = own<Entry>(value, "prompt_truncated");
  const replyTruncated = own<Entry>(value, "reply_truncated");
  const numbers = (
    ["prompt_tokens", "completion_tokens", "total_tokens", "tokens_per_second", "prompt_tokens_per_second", "decode_ms", "first_token_ms"] as const
  ).map((key) => amount(own<Entry>(value, key)));
  const stopReason = textOrNull(own<Entry>(value, "stop_reason"));
  const error = textOrNull(own<Entry>(value, "error"));
  if (
    typeof id !== "string" ||
    typeof route !== "string" ||
    model === undefined ||
    typeof withKey !== "boolean" ||
    typeof status !== "string" ||
    !STATUSES.includes(status) ||
    typeof startedAt !== "number" ||
    typeof durationMs !== "number" ||
    typeof promptPreview !== "string" ||
    typeof promptTruncated !== "boolean" ||
    typeof replyTruncated !== "boolean" ||
    numbers.some((one) => one === undefined) ||
    stopReason === undefined ||
    error === undefined
  ) {
    return undefined;
  }
  const [promptTokens, completionTokens, totalTokens, tokensPerSecond, promptTokensPerSecond, decodeMs, firstTokenMs] = numbers as (number | null)[];
  return {
    id,
    route,
    model,
    withKey,
    status: status as RowStatus,
    startedAt,
    durationMs,
    promptPreview,
    promptTruncated,
    replyTruncated,
    promptTokens: promptTokens ?? null,
    completionTokens: completionTokens ?? null,
    totalTokens: totalTokens ?? null,
    tokensPerSecond: tokensPerSecond ?? null,
    promptTokensPerSecond: promptTokensPerSecond ?? null,
    decodeMs: decodeMs ?? null,
    firstTokenMs: firstTokenMs ?? null,
    stopReason,
    error,
  };
}

/** The queue, `null`, or `undefined` when wrong. */
function readQueue(value: unknown): Queue | null | undefined {
  if (value === null) {
    return null;
  }
  const parts = (["capacity", "active", "queued", "free"] as const).map((key) => amount(own<Queue>(value, key)));
  if (parts.some((one) => typeof one !== "number")) {
    return undefined;
  }
  const [capacity, active, queued, free] = parts as number[];
  return { capacity: capacity ?? 0, active: active ?? 0, queued: queued ?? 0, free: free ?? 0 };
}

/** `GET /admin/requests`'s answer (S-21.21); a row with a bad field is left out. */
export function readMonitor(value: unknown): Monitor | undefined {
  const status = own<Listed2>(value, "status");
  const activeModel = textOrNull(own<Listed2>(value, "active_model"));
  const contextLength = amount(own<Listed2>(value, "context_length"));
  const queue = readQueue(own<Listed2>(value, "queue"));
  const enabled = own<Listed2>(value, "enabled");
  const entries = own<Listed2>(value, "entries");
  if (typeof status !== "string" || activeModel === undefined || contextLength === undefined || queue === undefined || typeof enabled !== "boolean" || !Array.isArray(entries)) {
    return undefined;
  }
  const rows = entries.map(readRow).filter((row): row is RequestRow => row !== undefined);
  return { status, activeModel, contextLength, queue, enabled, rows };
}

/** `GET /admin/requests/{id}`'s answer (S-21.22). */
export function readRequest(value: unknown): RequestFull | undefined {
  const row = readRow(value);
  const reply = own<Full>(value, "reply");
  const prompt = textOrNull(own<Full>(value, "prompt"));
  if (row === undefined || typeof reply !== "string" || prompt === undefined) {
    return undefined;
  }
  return { ...row, reply, prompt };
}

/** The address of one row in full, with its prompt. */
export function requestAddress(id: string): PathOf<"GET"> {
  return `/admin/requests/${encodeURIComponent(id)}?include_prompt=true`;
}

/** How much of a prompt's first line the list shows (the sketch). */
const FIRST_LINE = 90;

/**
 * The line of `prompt` the list shows (decision 538): its first `user:`
 * line, else its first line with words, cut to 90 characters.
 */
export function firstLine(prompt: string): string {
  const lines = prompt.split("\n").filter((line) => line.trim() !== "");
  const line = lines.find((one) => one.startsWith("user:")) ?? lines[0] ?? "";
  return Array.from(line).slice(0, FIRST_LINE).join("");
}

/** A status as the sketch writes it. */
export function statusWords(status: RowStatus): string {
  return { running: "Running", completed: "Done", error: "Failed", cancelled: "Stopped" }[status];
}

/** Who sent it (the sketch). */
export function fromWords(withKey: boolean): string {
  return withKey ? "A program with the key" : "A program on this computer, no key";
}

/** A count with thousands marked, or "—". */
function count(value: number | null): string {
  return value === null ? "—" : Math.round(value).toLocaleString("en-US");
}

/** Milliseconds as seconds with one decimal: "4.2 s". */
export function secondsText(ms: number): string {
  return `${(ms / 1000).toFixed(1)} s`;
}

/** "52 → 412", "52 → —", or "—" when neither is known. */
export function tokensText(prompt: number | null, reply: number | null): string {
  return prompt === null && reply === null ? "—" : `${count(prompt)} → ${count(reply)}`;
}

/** "66.4 /s", or "—". */
export function speedText(perSecond: number | null): string {
  return perSecond === null ? "—" : `${perSecond.toFixed(1)} /s`;
}

/** Two digits. */
function two(value: number): string {
  return String(value).padStart(2, "0");
}

/** A time in seconds since 1970 as the local "14:22:41". */
export function clockText(seconds: number): string {
  const at = new Date(seconds * 1000);
  return `${two(at.getHours())}:${two(at.getMinutes())}:${two(at.getSeconds())}`;
}

/** "Clear finished"'s question (the sketch). */
export function clearQuestion(finished: number): string {
  return finished === 1
    ? "Clear the 1 finished request? Its prompt and reply are gone for good. Requests still running stay."
    : `Clear the ${finished.toLocaleString("en-US")} finished requests? Their prompts and replies are gone for good. Requests still running stay.`;
}

/** A speed in tokens per second, or "—". */
function perSecond(value: number | null): string {
  return value === null ? "—" : `${value.toFixed(1)} tokens/s`;
}

/** Milliseconds, or "—". */
function millis(value: number | null): string {
  return value === null ? "—" : `${count(value)} ms`;
}

/** An opened row's numbers, as label and value (the sketch). */
export function numbers(row: RequestFull): [string, string][] {
  return [
    ["Status", row.status === "cancelled" ? "Stopped (the program went away or stopped it)" : statusWords(row.status)],
    ["Stop reason", row.stopReason ?? "—"],
    ["Time", secondsText(row.durationMs)],
    ["First words after", millis(row.firstTokenMs)],
    ["Prompt tokens", count(row.promptTokens)],
    ["Reply tokens", count(row.completionTokens)],
    ["Total tokens", count(row.totalTokens)],
    ["Writing speed", perSecond(row.tokensPerSecond)],
    ["Reading speed", perSecond(row.promptTokensPerSecond)],
    ["Writing time", millis(row.decodeMs)],
    ["From", fromWords(row.withKey)],
    ["Monitor id", row.id],
  ];
}
