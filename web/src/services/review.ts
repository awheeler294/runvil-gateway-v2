// The review of the changes waiting to be applied (S-20.21, S-2.8, E-1.3),
// from `GET /admin/config-pending`, read field by field: each change's
// setting or entry, its value now and after, and when it takes effect; a
// key only as "(new key)", "(removed)" or "(unchanged)" (as the approved bar
// sketch shows them); whether a restart is needed and whether gateway.toml
// was changed by hand since. No call and no page.

import { at, filled, list, objectOf, text } from "./fields.ts";

/** The review's line when a change needs a restart (S-20.21). */
export const RESTART_LINE = "Some of these take effect when the Gateway restarts.";

/** The notice after an apply needing a restart, until the page is reopened (S-20.21). */
export const RESTART_NOTICE = "Restart the Gateway for these changes: Quit it from the tray and start it again.";

/** One change, in words. */
export interface ReviewRow {
  /** The setting or entry (`local.max_loaded_models`, `endpoint.groq`). */
  readonly path: string;
  readonly now: string;
  readonly after: string;
  /** When it takes effect: "at once", "next request", "next load", "next download" or "next start". */
  readonly when: string;
  /** A key, shown only by those words. */
  readonly secret: boolean;
  /** It takes effect only when the Gateway restarts. */
  readonly restart: boolean;
}

/** The staged edit, as the bar's review shows it. */
export interface Review {
  readonly pending: boolean;
  /** The revision of this read (E-1.1), carried by Apply and Revert (decision 453). */
  readonly revision: string | null;
  readonly restartRequired: boolean;
  /** `file_changed_since_staged` (E-1.3): Apply is refused until staged again or reverted. */
  readonly fileChanged: boolean;
  /** The staged document (S-2.6's shape), or `null` when nothing is staged. */
  readonly config: Readonly<Record<string, unknown>> | null;
  readonly rows: readonly ReviewRow[];
}

/** When a change takes effect, in words (S-2.6's `applies`). */
const WHEN: Readonly<Record<string, string>> = {
  apply: "at once",
  next_request: "next request",
  next_load: "next load",
  next_download: "next download",
  next_start: "next start",
};

/** `applies` in words; one the page doesn't know shows as written. */
export function whenWord(applies: string): string {
  return WHEN[applies] ?? applies;
}

/** A value as text: "—" for none, text as written (`""` quoted), anything else as JSON. */
export function valueText(value: unknown): string {
  if (value === null || value === undefined) {
    return "—";
  }
  if (typeof value === "string") {
    return value === "" ? '""' : value;
  }
  return JSON.stringify(value);
}

/** One row, or `undefined` without a path. */
function readRow(value: unknown): ReviewRow | undefined {
  const path = filled(at(value, "path"));
  if (path === null) {
    return undefined;
  }
  const applies = text(at(value, "applies"), "");
  const secret = at(value, "secret") === true;
  const running = at(value, "running");
  const pending = at(value, "pending");
  return {
    path,
    now: secret ? (running === null || running === undefined ? "—" : "(unchanged)") : valueText(running),
    after: secret ? (pending === null || pending === undefined ? "(removed)" : "(new key)") : valueText(pending),
    when: whenWord(applies),
    secret,
    restart: applies === "next_start" || at(value, "restart_required") === true,
  };
}

/** A `GET /admin/config-pending` answer, or `undefined` without a `changes` list. */
export function readReview(value: unknown): Review | undefined {
  const changes = at(value, "changes");
  if (!Array.isArray(changes)) {
    return undefined;
  }
  return {
    pending: at(value, "pending") === true,
    revision: filled(at(value, "revision")),
    restartRequired: at(value, "restart_required") === true,
    fileChanged: at(value, "file_changed_since_staged") === true,
    config: objectOf(at(value, "config")) ?? null,
    rows: list(changes)
      .map(readRow)
      .filter((row) => row !== undefined),
  };
}
