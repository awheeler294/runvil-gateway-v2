// The Local details panel's rules (S-20.10, S-20.11), apart from drawing
// it: what the selected model's panel shows and which button it offers.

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
export type Does = "load" | "unload";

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
  const busy = pending?.kind === "unload";
  return row.loaded ? { label: "✓ Loaded", does: busy ? null : "unload" } : { label: "Load", does: busy ? null : "load" };
}

/** "Unload" while loaded or loading; it cannot be pressed while already asked. */
function unloadButton(row: LibraryRow, pending: Pending | undefined): Button | null {
  const loading = pending?.kind === "load" || row.state === "loading" || row.state === "downloading";
  if (!row.loaded && !loading) {
    return null;
  }
  const asked = pending?.kind === "unload" || (pending?.kind === "load" && pending.cancelling);
  return { label: "Unload", does: asked ? null : "unload" };
}

/** The panel for `row`, with its model-info `info`, a pending load or unload, and the memory. */
export function detailsView(
  row: LibraryRow,
  info: Info | undefined,
  pending: Pending | undefined,
  memory: Memory,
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
  };
}
