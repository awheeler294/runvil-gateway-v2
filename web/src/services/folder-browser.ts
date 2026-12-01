// The folder window's calls (S-20.41, S-19.21 to S-19.23): one folder's
// subfolders from `GET /admin/folders?path=&show_hidden=`, read field by
// field (the folder as the disk names it, the folder above when it may be
// browsed, each subfolder's name, and the places to start from). Each ask
// is a call of its own, never shared. A refusal, and every other failure
// (no answer, an answer the page can't read, a 401), comes back as S-20.6's
// words for the window to show inside it, where a red notice would be
// hidden behind the window (decision 528); the banner and the sign-out
// still happen as everywhere.

import type { PathOf } from "../core/api.ts";
import { readHere, send, unreadable } from "../core/api.ts";
import type { Answer } from "../core/bridge.ts";
import type { BrowseFoldersAnswer } from "../types/operations.ts";
import { type Loose, filled, list, loose } from "./fields.ts";

export type { Answer };

/** The route (S-19.21). */
export const FOLDERS = "/admin/folders";

/** One subfolder (S-19.23's `entries`). */
export interface Subfolder {
  readonly name: string;
  readonly hidden: boolean;
}

/** A folder's answer, as the window uses it (S-19.23). */
export interface Listing {
  /** The folder, as the disk names it. */
  readonly current: string;
  /** The folder above, or `null` at the top of what may be browsed. */
  readonly parent: string | null;
  readonly entries: readonly Subfolder[];
  /** The places to start from (decision 527). */
  readonly suggestions: readonly string[];
}

/** What one ask gave: the folder, a failure's words, or nothing (the page may not call). */
export type Browsed =
  | { readonly kind: "listed"; readonly listing: Listing }
  | { readonly kind: "failed"; readonly words: string }
  | { readonly kind: "none" };

/** The address for `path` (empty: the home folder), listing hidden folders only when `hidden`. */
export function folderAddress(path: string, hidden: boolean): PathOf<"GET"> {
  return `${FOLDERS}?path=${encodeURIComponent(path)}${hidden ? "&show_hidden=1" : ""}`;
}

/** A folder answer, or `undefined` without its `current` folder. */
export function readListing(value: unknown): Listing | undefined {
  const reply = loose<BrowseFoldersAnswer>(value);
  const current = filled(reply.current);
  if (current === null) {
    return undefined;
  }
  const entries: Subfolder[] = [];
  for (const raw of list(reply.entries)) {
    const entry: Loose<BrowseFoldersAnswer["entries"][number]> = loose<BrowseFoldersAnswer["entries"][number]>(raw);
    const name = filled(entry.name);
    if (name !== null) {
      entries.push({ name, hidden: entry.hidden === true });
    }
  }
  return {
    current,
    parent: filled(reply.parent),
    entries,
    suggestions: list(reply.suggestions).filter((place): place is string => typeof place === "string" && place !== ""),
  };
}

/** The path of the subfolder `name` of `current`, with the separator `current` uses. */
export function insideOf(current: string, name: string): string {
  if (current.endsWith("\\") || current.endsWith("/")) {
    return `${current}${name}`;
  }
  return `${current}${current.includes("\\") ? "\\" : "/"}${name}`;
}

/** What the browser needs: the page's own, or a test's. */
export interface FolderBrowserDeps {
  send(method: "GET", path: PathOf<"GET">, body: null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says, a failure as words (`readHere`). */
  readHere(answer: Answer): { readonly json: unknown } | { readonly words: string };
}

/** Asks one folder. */
export type BrowseFolder = (path: string, hidden: boolean) => Promise<Browsed>;

/** A folder browser on `deps`. */
export function folderBrowser(deps: FolderBrowserDeps): BrowseFolder {
  return async (path, hidden) => {
    const answer = await deps.send("GET", folderAddress(path, hidden), null);
    if (answer === undefined) {
      return { kind: "none" };
    }
    const read = deps.readHere(answer);
    if ("words" in read) {
      return { kind: "failed", words: read.words };
    }
    const listing = readListing(read.json);
    return listing === undefined ? { kind: "failed", words: unreadable(answer.status) } : { kind: "listed", listing };
  };
}

/** The page's folder browser. */
export const browseFolder: BrowseFolder = folderBrowser({ send, readHere });
