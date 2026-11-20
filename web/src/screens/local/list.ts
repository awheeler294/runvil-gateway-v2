// The Local list's rules (S-20.9), apart from drawing it: the filters, the
// count, each row's words, and which row is selected.

import type { LibraryRow } from "../../services/library.ts";
import type { Loads, Pending } from "../../services/loads.ts";

/** A filter of the list. */
export type Filter = "all" | "downloaded" | "available";

/** The filters, in the design's order. */
export const FILTERS: readonly { readonly id: Filter; readonly label: string }[] = [
  { id: "all", label: "All" },
  { id: "downloaded", label: "Downloaded" },
  { id: "available", label: "Available" },
];

/** The rows `filter` shows: All, Downloaded (`downloaded`), Available (not). */
export function filtered(rows: readonly LibraryRow[], filter: Filter): readonly LibraryRow[] {
  if (filter === "all") {
    return rows;
  }
  return rows.filter((row) => row.downloaded === (filter === "downloaded"));
}

/** The count of rows shown. */
export function countText(count: number): string {
  return `${count} ${count === 1 ? "model" : "models"}`;
}

/** The longest title shown whole. */
export const TITLE_MAX = 30;

/** A title as a row shows it: cut at 30 characters with "…", whole on hover. */
export function cut(title: string): { text: string; whole: string | null } {
  const characters = Array.from(title);
  return characters.length > TITLE_MAX
    ? { text: `${characters.slice(0, TITLE_MAX).join("")}…`, whole: title }
    : { text: title, whole: null };
}

/** The row to select: `selected` while it is listed, else the first. */
export function choose(rows: readonly LibraryRow[], selected: string | null): string | null {
  if (selected !== null && rows.some((row) => row.name === selected)) {
    return selected;
  }
  return rows[0]?.name ?? null;
}

/** "Loading…" or "Downloading…" while the row's state, or a load the page sent, says so. */
export function rowStatus(row: LibraryRow, pending: Pending | undefined): string | null {
  if (pending?.kind === "load") {
    return pending.progress?.phase === "downloading" ? "Downloading…" : "Loading…";
  }
  if (row.state === "loading") {
    return "Loading…";
  }
  return row.state === "downloading" ? "Downloading…" : null;
}

/** What a row shows. */
export interface RowView {
  readonly name: string;
  /** The title, cut. */
  readonly text: string;
  /** The whole title for the hover text, when cut. */
  readonly whole: string | null;
  readonly author: string;
  /** The "● Loaded" chip. */
  readonly loaded: boolean;
  /** "Loading…", "Downloading…" or nothing. */
  readonly status: string | null;
  readonly selected: boolean;
}

/** The rows as they are shown. */
export function rowViews(rows: readonly LibraryRow[], selected: string | null, loads: Loads): RowView[] {
  return rows.map((row) => {
    const title = cut(row.title);
    return {
      name: row.name,
      text: title.text,
      whole: title.whole,
      author: row.author,
      loaded: row.loaded,
      status: rowStatus(row, loads[row.name]),
      selected: row.name === selected,
    };
  });
}
