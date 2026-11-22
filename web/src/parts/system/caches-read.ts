// Reading the cache routes' answers (S-20.33), in the shapes of
// docs/openapi.json (web/src/types/api.ts): `GET /admin/caches` (S-19.36),
// `GET /admin/caches/{key}` (S-19.37) and `POST /admin/caches/clear`
// (S-19.38). Only the fields the card shows are read. A missing field, or
// one of another kind, reads as empty and never breaks the card.

import type { ClearCachesAnswer, ListCacheEntriesAnswer, ListCachesAnswer } from "../../types/api.ts";

type Row = ListCachesAnswer["caches"][number];

/** One row of `GET /admin/caches`, as the card uses it. */
export interface CacheRow {
  readonly key: string;
  /** `packages`, `compile`, `models` or `gateway`. */
  readonly group: string;
  readonly paths: readonly string[];
  readonly measuredPaths: readonly string[];
  readonly size: number;
  /** Entries directly in its measured folders. */
  readonly entries: number;
  readonly present: boolean;
  readonly clearable: boolean;
  /** What a clear would remove now, in bytes. */
  readonly clearSize: number;
  readonly blocked: string | null;
}

/** `GET /admin/caches` (S-19.36). */
export interface Caches {
  readonly rows: readonly CacheRow[];
  /** `total_bytes`, or `null`. */
  readonly total: number | null;
  /** `free_bytes`, or `null`. */
  readonly free: number | null;
  readonly refreshing: boolean;
}

/** One entry of a breakdown (S-19.37). */
export interface Entry {
  readonly name: string;
  readonly path: string;
  readonly size: number;
}

/** `GET /admin/caches/{key}` (S-19.37). */
export interface Entries {
  readonly entries: readonly Entry[];
  readonly truncated: boolean;
}

/** One result of a clear (S-19.38). */
export interface Result {
  readonly key: string;
  readonly freed: number;
  readonly errors: readonly string[];
}

/** `POST /admin/caches/clear` (S-19.38). */
export interface Cleared {
  readonly results: readonly Result[];
  readonly freed: number;
  /** The sizes measured again, or `undefined`. */
  readonly sizes: Caches | undefined;
}

/** `value` as an object's fields, or `undefined`. */
function fields<T>(value: unknown): Partial<Record<keyof T, unknown>> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Partial<Record<keyof T, unknown>>) : undefined;
}

/** `value` when it is text, else `null`. */
function text(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

/** `value` when it is a whole number at least 0, else `null`. */
function count(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null;
}

/** The texts in `value`, when it is a list. */
function texts(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((one): one is string => typeof one === "string") : [];
}

/** One row, or `undefined` when it names no cache. */
function readRow(value: unknown): CacheRow | undefined {
  const row = fields<Row>(value);
  const key = text(row?.key);
  if (row === undefined || key === null || key === "") {
    return undefined;
  }
  return {
    key,
    group: text(row.group) ?? "",
    paths: texts(row.paths),
    measuredPaths: texts(row.measured_paths),
    size: count(row.size_bytes) ?? 0,
    entries: count(row.entry_count) ?? 0,
    present: row.present === true,
    clearable: row.clearable === true,
    clearSize: count(row.clear_size_bytes) ?? 0,
    blocked: text(row.blocked_reason),
  };
}

/** A `GET /admin/caches` answer, or `undefined` when it is none. */
export function readCaches(value: unknown): Caches | undefined {
  const answer = fields<ListCachesAnswer>(value);
  if (answer === undefined) {
    return undefined;
  }
  const rows = Array.isArray(answer.caches) ? answer.caches : [];
  return {
    rows: rows.map(readRow).filter((row) => row !== undefined),
    total: count(answer.total_bytes),
    free: count(answer.free_bytes),
    refreshing: answer.refreshing === true,
  };
}

/** One entry, or `undefined` when it has no name. */
function readEntry(value: unknown): Entry | undefined {
  const entry = fields<ListCacheEntriesAnswer["entries"][number]>(value);
  const name = text(entry?.name);
  if (entry === undefined || name === null) {
    return undefined;
  }
  return { name, path: text(entry.path) ?? "", size: count(entry.size_bytes) ?? 0 };
}

/** A `GET /admin/caches/{key}` answer, or `undefined` when it is none. */
export function readEntries(value: unknown): Entries | undefined {
  const answer = fields<ListCacheEntriesAnswer>(value);
  if (answer === undefined) {
    return undefined;
  }
  const entries = Array.isArray(answer.entries) ? answer.entries : [];
  return { entries: entries.map(readEntry).filter((entry) => entry !== undefined), truncated: answer.truncated === true };
}

/** One result, or `undefined` when it names no cache. */
function readResult(value: unknown): Result | undefined {
  const result = fields<ClearCachesAnswer["results"][number]>(value);
  const key = text(result?.key);
  if (result === undefined || key === null) {
    return undefined;
  }
  return { key, freed: count(result.freed_bytes) ?? 0, errors: texts(result.errors) };
}

/** A `POST /admin/caches/clear` answer, or `undefined` when it is none. */
export function readCleared(value: unknown): Cleared | undefined {
  const answer = fields<ClearCachesAnswer>(value);
  if (answer === undefined) {
    return undefined;
  }
  const results = Array.isArray(answer.results) ? answer.results : [];
  return {
    results: results.map(readResult).filter((result) => result !== undefined),
    freed: count(answer.freed_bytes) ?? 0,
    sizes: readCaches(answer.sizes),
  };
}
