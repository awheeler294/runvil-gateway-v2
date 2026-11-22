// The Local details panel's rules (S-20.10 to S-20.13), apart from drawing
// it: what the selected model's panel shows, which button it offers,
// "Remove from disk" with what it frees and its confirmation, and "Show in
// Explorer" (S-20.34).

import type { Mode } from "../../core/registry.ts";
import type { LibraryRow } from "../../services/library.ts";
import type { Pending, Progress } from "../../services/loads.ts";
import { type Fit, type Memory, fitFor } from "../../services/system.ts";

/** What `GET /admin/model-info` adds (S-9.17): `vision`, `native_context`. */
export interface Info {
  readonly vision: boolean;
  /** Tokens, or `null` when not known. */
  readonly context: number | null;
}

/** A `GET /admin/model-info` answer, or `undefined` when it is none. */
export function readInfo(value: unknown): Info | undefined {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  const answer = value as Record<string, unknown>;
  const context = answer["native_context"];
  return {
    vision: answer["vision"] === true,
    context: typeof context === "number" && Number.isInteger(context) && context > 0 ? context : null,
  };
}

/** "<n>k context", n in thousands of 1,024 tokens, rounded (at least 1). */
export function contextText(tokens: number | null): string | null {
  return tokens === null || tokens <= 0 ? null : `${Math.max(1, Math.round(tokens / 1024))}k context`;
}

/** A size in GB (10⁹ bytes): one decimal below 100, whole above; `null` when not a size. */
export function sizeText(bytes: number): string | null {
  if (!Number.isFinite(bytes) || bytes < 0) {
    return null;
  }
  const gb = bytes / 1e9;
  return `${gb < 100 ? gb.toFixed(1) : Math.round(gb).toString()} GB`;
}

/**
 * "Downloading… <p>%" while downloading, else "Loading… <p>%"; a
 * percentage only while downloading, loading or ready (a figure left from
 * an earlier load is not shown, S-10.22).
 */
export function progressText(progress: Progress | null): string {
  const words = progress?.phase === "downloading" ? "Downloading…" : "Loading…";
  const shown = progress !== null && ["downloading", "loading", "ready"].includes(progress.phase);
  const fraction = shown ? progress.fraction : null;
  return fraction === null ? words : `${words} ${Math.floor(fraction * 100)}%`;
}

/** What a button does; `null` while it cannot be pressed. */
export type Does = "load" | "unload" | "remove" | "confirm-remove" | "cancel-remove" | "reveal";

/** What the panel says once the file manager opened (the owner's sketch). */
export const REVEALED = "File Explorer opened at the model’s file.";

/**
 * The body of `POST /admin/reveal` for `row` (S-20.34, S-19.31): the repo
 * for a model with one, else (in a browser only: Workshop's panel shows no
 * paths, S-3.9) its first file with its name; `null` when it is not offered,
 * as for a model with nothing on disk.
 */
export function revealBody(row: LibraryRow, mode: Mode): string | null {
  if (!row.downloaded) {
    return null;
  }
  if (row.repo !== null) {
    return JSON.stringify({ model: row.repo });
  }
  if (mode === "panel" || row.file === null) {
    return null;
  }
  return JSON.stringify({ path: row.file, model: row.name });
}

/** "Show in Explorer" for the selected model, when offered. */
export interface Reveal {
  /** Its call is on its way. */
  readonly sending: boolean;
  /** The file manager opened. */
  readonly done: boolean;
}

/** The note of a model Remove from disk would not delete (S-20.12). */
export const NOT_REMOVED_HERE = "Stored outside the Gateway's models folder; not removed here.";

/** What the screen knows of a removal of the selected model. */
export interface Removal {
  /** What it would free (S-20.13), `undefined` while not known. */
  readonly frees: number | undefined;
  /** Its confirmation is shown. */
  readonly confirming: boolean;
}

/** No removal asked, nothing known yet. */
export const NO_REMOVAL: Removal = { frees: undefined, confirming: false };

/** A button of the panel. */
export interface Button {
  readonly label: string;
  readonly does: Does | null;
}

/** What the panel shows for the selected model. */
export interface DetailsView {
  readonly name: string;
  readonly title: string;
  readonly author: string;
  /** "Vision" and "<n>k context", when known. */
  readonly tags: readonly string[];
  readonly quant: string;
  /** In GB; `null` when not downloaded. */
  readonly size: string | null;
  readonly fit: Fit | null;
  /** The row's button, or `null`. */
  readonly button: Button | null;
  /** The note in the button's place ("File not found"), or `null`. */
  readonly note: string | null;
  /** "Unload", while loaded or loading (it then cancels the load, S-10.9). */
  readonly unload: Button | null;
  /** A failed model's error, shown as text. */
  readonly error: string | null;
  /** "Remove from disk" for a downloaded model, greyed when not removable (S-20.12). */
  readonly remove: Button | null;
  /** "Frees <n> GB" once known (S-20.13). */
  readonly frees: string | null;
  /** Why it is greyed, or `null`. */
  readonly removeNote: string | null;
  /** The confirmation's question while it shows, with Remove and Cancel. */
  readonly confirm: string | null;
  /** "Show in Explorer" (S-20.34), or `null` when not offered. */
  readonly reveal: Button | null;
  /** What it says once the file manager opened, or `null`. */
  readonly revealed: string | null;
}

/** The row's button (S-20.10, S-20.11). */
function button(row: LibraryRow, pending: Pending | undefined): Button | null {
  if (pending?.kind === "load") {
    return { label: progressText(pending.progress), does: null };
  }
  if (row.state === "loading" || row.state === "downloading") {
    return { label: row.state === "downloading" ? "Downloading…" : "Loading…", does: null };
  }
  if (!row.downloaded) {
    // "↓ Download" for a model with a repo comes with downloads (S-20.18).
    return null;
  }
  const busy = pending !== undefined;
  return row.loaded ? { label: "✓ Loaded", does: busy ? null : "unload" } : { label: "Load", does: busy ? null : "load" };
}

/** "Unload" while loaded or loading; it cannot be pressed while already asked. */
function unloadButton(row: LibraryRow, pending: Pending | undefined): Button | null {
  const loading = pending?.kind === "load" || row.state === "loading" || row.state === "downloading";
  if (!row.loaded && !loading) {
    return null;
  }
  const asked = pending?.kind === "unload" || pending?.kind === "remove" || (pending?.kind === "load" && pending.cancelling);
  return { label: "Unload", does: asked ? null : "unload" };
}

/** "Remove from disk", what it frees, its note and its confirmation (S-20.12, S-20.13). */
function removeParts(
  row: LibraryRow,
  pending: Pending | undefined,
  removal: Removal,
): Pick<DetailsView, "remove" | "frees" | "removeNote" | "confirm"> {
  // Greyed, with its note, whenever `removable` is false (S-20.12).
  if (!row.removable) {
    return { remove: { label: "Remove from disk", does: null }, frees: null, removeNote: NOT_REMOVED_HERE, confirm: null };
  }
  const frees = removal.frees === undefined ? null : sizeText(removal.frees);
  // Not while a load, unload or removal of the model is pending: its
  // removal would not be sent.
  const open = frees !== null && pending === undefined;
  return {
    // Pressed only once the number its question gives is known.
    remove: { label: "Remove from disk", does: open && !removal.confirming ? "remove" : null },
    frees: frees === null ? null : `Frees ${frees}`,
    removeNote: null,
    confirm: open && removal.confirming ? `Remove ${row.title} ${row.quant} from disk? This frees ${frees}.` : null,
  };
}

/**
 * The panel for `row`, with its model-info `info`, a pending call, the
 * memory, its removal and "Show in Explorer" (`null`: not offered).
 */
export function detailsView(
  row: LibraryRow,
  info: Info | undefined,
  pending: Pending | undefined,
  memory: Memory,
  removal: Removal = NO_REMOVAL,
  reveal: Reveal | null = null,
): DetailsView {
  const tags: string[] = [];
  if (info?.vision === true) {
    tags.push("Vision");
  }
  const context = contextText(info?.context ?? null);
  if (context !== null) {
    tags.push(context);
  }
  const size = row.downloaded ? row.sizeBytes : 0;
  return {
    name: row.name,
    title: row.title,
    author: row.author,
    tags,
    quant: row.quant,
    size: sizeText(size),
    fit: fitFor(size, memory) ?? null,
    button: button(row, pending),
    note: !row.downloaded && row.repo === null ? "File not found" : null,
    unload: unloadButton(row, pending),
    error: row.state === "failed" ? row.error : null,
    ...removeParts(row, pending, removal),
    reveal: reveal === null ? null : { label: "Show in Explorer", does: reveal.sending ? null : "reveal" },
    revealed: reveal?.done === true ? REVEALED : null,
  };
}
