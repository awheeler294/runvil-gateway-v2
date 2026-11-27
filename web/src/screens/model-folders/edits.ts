// The changes the Model folders screen makes to `local.scan_dirs` (S-20.41,
// S-19.16, decision 525), as plain values with no call and no page. A
// folder is added as plain text, once: one already listed (spaces ignored,
// and letter case for a Windows path) is not added again. "include
// subfolders" writes `{ path, subfolders = true }`, and turning it off
// writes plain text again; every other folder, and every other setting,
// goes back exactly as written (the stager leaves every other setting as
// read, byte for byte). A folder is found at its place in the list shown,
// or by its path when the list moved since.

/** One change to the list. */
export type Edit =
  | { readonly kind: "add"; readonly path: string }
  | { readonly kind: "remove"; readonly index: number; readonly path: string }
  | { readonly kind: "subfolders"; readonly index: number; readonly path: string; readonly on: boolean };

/** An entry's folder as written: the text, or `{ path }`'s; `null` for anything else. */
export function entryPath(entry: unknown): string | null {
  if (typeof entry === "string") {
    return entry;
  }
  if (entry !== null && typeof entry === "object" && !Array.isArray(entry)) {
    const path = (entry as Record<string, unknown>)["path"];
    return typeof path === "string" ? path : null;
  }
  return null;
}

/** Whether an entry includes its subfolders (`{ path, subfolders = true }`). */
export function entrySubfolders(entry: unknown): boolean {
  return entry !== null && typeof entry === "object" && (entry as Record<string, unknown>)["subfolders"] === true;
}

/** A Windows path: a drive letter, or a backslash. */
function windowsPath(path: string): boolean {
  return /^[A-Za-z]:/.test(path) || path.includes("\\");
}

/** Whether `a` and `b` name the same folder: spaces around ignored, and letter case for a Windows path. */
export function sameFolder(a: string, b: string): boolean {
  const left = a.trim();
  const right = b.trim();
  if (left === right) {
    return true;
  }
  return windowsPath(left) && windowsPath(right) && left.toLowerCase() === right.toLowerCase();
}

/** Where the folder of `edit` is: at its place when it is still there, else the first with its path. */
function placeOf(entries: readonly unknown[], index: number, path: string): number | null {
  const there = entryPath(entries[index]);
  if (there !== null && there.trim() === path.trim()) {
    return index;
  }
  const found = entries.findIndex((entry) => {
    const written = entryPath(entry);
    return written !== null && sameFolder(written, path);
  });
  return found === -1 ? null : found;
}

/** `entries` with `edit` made, or `null` when it changes nothing. */
export function edited(entries: readonly unknown[], edit: Edit): unknown[] | null {
  if (edit.kind === "add") {
    const path = edit.path.trim();
    const listed = entries.some((entry) => {
      const written = entryPath(entry);
      return written !== null && sameFolder(written, path);
    });
    return path === "" || listed ? null : [...entries, path];
  }
  const at = placeOf(entries, edit.index, edit.path);
  if (at === null) {
    return null;
  }
  const next = [...entries];
  if (edit.kind === "remove") {
    next.splice(at, 1);
    return next;
  }
  const entry = entries[at];
  const path = entryPath(entry);
  if (path === null || entrySubfolders(entry) === edit.on) {
    return null;
  }
  next[at] = edit.on ? { path, subfolders: true } : path;
  return next;
}

/** Where the folders are in the settings document. */
export const SCAN_DIRS = ["local", "scan_dirs"] as const;

/**
 * `edit` as a change of the `local.scan_dirs` value as read (none yet when
 * it is not a list): the new list, or `undefined` when nothing changes.
 */
export function scanDirsChange(edit: Edit): (current: unknown) => unknown[] | undefined {
  return (current) => edited(Array.isArray(current) ? current : [], edit) ?? undefined;
}
