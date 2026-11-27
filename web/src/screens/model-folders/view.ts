// What the Model folders screen shows (S-20.41, S-19.18), as the approved
// sketch sketches/model-folders-v2.html draws it, as plain values with no
// call and no page. Its rows are the staged folders (or the saved ones
// when nothing is staged), each matched with the folder in effect for its
// status and count, else "Not applied yet" and "—" (decision 524); then
// the `--scan-dir` folders, "For this run only", never removable. Statuses
// in plain words; the suggested chips leave out every folder listed.

import type { FolderReport, ScanFolders } from "../../services/scan-folders.ts";
import { entryPath, entrySubfolders, sameFolder } from "./edits.ts";

export type { FolderReport, ScanFolders };

/** A folder added but not applied yet (the approved sketch). */
export const NOT_APPLIED = "Not applied yet";

/** Under a `--scan-dir` folder (the approved sketch). */
export const RUN_ONLY = "For this run only (--scan-dir)";

/** When every suggested folder is listed, or none is suggested. */
export const NO_SUGGESTIONS = "No suggestions.";

/** A status pill: its words and colour. */
export interface StatusView {
  readonly label: string;
  readonly tone: "good" | "warn" | "bad" | "plain";
}

/** One folder's row. */
export interface RowView {
  /** Its own name among the rows. */
  readonly key: string;
  /** Its place in `local.scan_dirs`, or `null` for a `--scan-dir` folder. */
  readonly index: number | null;
  /** As written. */
  readonly path: string;
  /** Its status, or `null`: "Not applied yet". */
  readonly status: StatusView | null;
  /** "<n> models", or "—" when not applied yet. */
  readonly count: string;
  readonly subfolders: boolean;
  /** A `--scan-dir` folder: for this run only, never removed here. */
  readonly runOnly: boolean;
}

/** Everything the screen shows. */
export interface FoldersView {
  /** Whether the folders have been read once. */
  readonly known: boolean;
  readonly rows: readonly RowView[];
  /** The suggested folders not listed. */
  readonly chips: readonly string[];
  /** Whether to say "No suggestions." (once the suggestions are known). */
  readonly noSuggestions: boolean;
  /** A change waits for its answer. */
  readonly busy: boolean;
}

/** The sketch's words for each status (S-19.18), and S-19.41's `slow` in amber (decision 529). */
const STATUS: Readonly<Record<string, StatusView>> = {
  ok: { label: "OK", tone: "good" },
  missing: { label: "Missing", tone: "bad" },
  permission_denied: { label: "No permission", tone: "bad" },
  unreadable: { label: "Unreadable", tone: "bad" },
  partial: { label: "Partly read", tone: "warn" },
  slow: { label: "Slow", tone: "warn" },
};

/** A status in words; one the page doesn't know shows as the Gateway gives it. */
export function statusView(status: string): StatusView {
  return STATUS[status] ?? { label: status === "" ? "—" : status, tone: "plain" };
}

/** "<n> models", with one in the singular. */
export function modelsText(count: number): string {
  return `${count} model${count === 1 ? "" : "s"}`;
}

/** The screen's view of the saved folders, the staged entries (`null`: none), the suggestions (`null`: not known yet). */
export function foldersView(saved: ScanFolders, staged: readonly unknown[] | null, suggested: readonly string[] | null, busy: boolean): FoldersView {
  const rows: RowView[] = [];
  const entries = staged ?? saved.entries;
  entries.forEach((entry, index) => {
    const path = entryPath(entry);
    if (path === null) {
      return;
    }
    const effect = saved.folders.find((folder) => sameFolder(folder.path, path));
    rows.push({
      key: `file:${index}`,
      index,
      path,
      status: effect === undefined ? null : statusView(effect.status),
      count: effect === undefined ? "—" : modelsText(effect.models),
      subfolders: entrySubfolders(entry),
      runOnly: false,
    });
  });
  saved.folders
    .filter((folder) => folder.source === "command_line")
    .forEach((folder, at) => {
      rows.push({
        key: `run:${at}`,
        index: null,
        path: folder.path,
        status: statusView(folder.status),
        count: modelsText(folder.models),
        subfolders: folder.subfolders,
        runOnly: true,
      });
    });
  const chips = (suggested ?? []).filter((folder) => !rows.some((row) => sameFolder(row.path, folder)));
  return { known: saved.known, rows, chips, noSuggestions: suggested !== null && chips.length === 0, busy };
}
