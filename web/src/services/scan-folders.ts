// The model folders (S-20.41, S-19.18, S-19.20, S-2.6), for the Model
// folders screen: the `local.scan_dirs` entries of `GET /admin/config`'s
// `config`, and its report of each folder in effect
// (`settings["local.scan_dirs"].folders`: path as written, subfolders,
// source, status and how many models), read field by field. One store,
// asked every 5 seconds while the screen watches and the page is showing,
// and at once after a change, an Apply or a Revert (decision 530). The
// staged edit's entries come from the changes bar's review; the suggested
// folders from `GET /admin/folders/suggested`.

import { forget, get, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import type { ConfigAnswer } from "../types/api.ts";
import type { SuggestFoldersAnswer } from "../types/operations.ts";
import { at, filled, list, loose, objectOf } from "./fields.ts";

/** The routes (S-2.6, S-19.20). */
export const CONFIG = "/admin/config";
export const SUGGESTED = "/admin/folders/suggested";

/** How often the folders are asked while showing (decision 530). */
export const FOLDERS_EVERY_MS = 5_000;

/** One folder in effect, as the report gives it (S-19.18). */
export interface FolderReport {
  /** As written in the settings or on the command line. */
  readonly path: string;
  readonly subfolders: boolean;
  /** `file`, or `command_line` for a `--scan-dir` folder (S-1.5). */
  readonly source: "file" | "command_line";
  /** `ok`, `missing`, `permission_denied`, `unreadable`, `partial` (or another word). */
  readonly status: string;
  /** How many models it holds. */
  readonly models: number;
}

/** The saved folders and the report: `known` once a first answer was read. */
export interface ScanFolders {
  readonly known: boolean;
  /** `config.local.scan_dirs` as written: text, or `{ path, subfolders }`. */
  readonly entries: readonly unknown[];
  readonly folders: readonly FolderReport[];
}

/** The `local.scan_dirs` entries of a settings document (empty when there are none). */
export function scanDirsOf(config: unknown): unknown[] {
  return list(at(at(config, "local"), "scan_dirs"));
}

/** One report row, or `undefined` without a path. */
function readFolder(value: unknown): FolderReport | undefined {
  const path = filled(at(value, "path"));
  if (path === null) {
    return undefined;
  }
  const status = at(value, "status");
  return {
    path,
    subfolders: at(value, "subfolders") === true,
    source: at(value, "source") === "command_line" ? "command_line" : "file",
    status: typeof status === "string" ? status : "",
    models: list(at(value, "models")).length,
  };
}

/** A `GET /admin/config` answer, or `undefined` without its `config` and `settings` objects. */
export function readScanFolders(value: unknown): ScanFolders | undefined {
  const reply = loose<ConfigAnswer>(value);
  const config = objectOf(reply.config);
  const settings = objectOf(reply.settings);
  if (config === undefined || settings === undefined) {
    return undefined;
  }
  return {
    known: true,
    entries: scanDirsOf(config),
    folders: list(at(settings["local.scan_dirs"], "folders"))
      .map(readFolder)
      .filter((folder) => folder !== undefined),
  };
}

/** What the changes bar knows of the staged edit, as these entries need it. */
interface StagedEdit {
  readonly dirty: boolean;
  readonly review: { readonly pending: boolean; readonly config: Readonly<Record<string, unknown>> | null } | null;
}

/**
 * The staged edit's `local.scan_dirs` entries, or `null` when nothing is
 * staged (or its review is not read yet): the saved entries show then.
 */
export function stagedScanDirs(now: StagedEdit): unknown[] | null {
  if (!now.dirty || now.review === null || !now.review.pending || now.review.config === null) {
    return null;
  }
  return scanDirsOf(now.review.config);
}

/** A `GET /admin/folders/suggested` answer's folders, or `undefined` without a `folders` list. */
export function readSuggested(value: unknown): string[] | undefined {
  const folders = loose<SuggestFoldersAnswer>(value).folders;
  if (!Array.isArray(folders)) {
    return undefined;
  }
  return folders.filter((folder): folder is string => typeof folder === "string" && folder !== "");
}

/** What the store needs: the page's own, or a test's. */
export interface ScanFoldersDeps {
  /** `GET /admin/config` (`fresh`: not an answer kept for identical asks), read as S-20.6 says. */
  ask(fresh: boolean): Promise<unknown>;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Shows S-20.6's notice for an answer that is not the one expected. */
  unreadable(): void;
}

/** The model folders' store. */
export interface ScanFoldersStore extends Watchable<ScanFolders> {
  /** Asks afresh now, and waits for the answer. */
  refresh(): Promise<void>;
}

/** A model folders store on `deps`. */
export function scanFoldersStore(deps: ScanFoldersDeps): ScanFoldersStore {
  let asked = 0;
  let used = 0;
  const made = makeStore<ScanFolders>({ known: false, entries: [], folders: [] }, () =>
    deps.every(FOLDERS_EVERY_MS, () => ask(false)),
  );

  async function ask(fresh: boolean): Promise<void> {
    asked += 1;
    const mine = asked;
    const value = await deps.ask(fresh);
    if (value === undefined || mine < used) {
      return;
    }
    const read = readScanFolders(value);
    if (read === undefined) {
      deps.unreadable();
      return;
    }
    used = mine;
    made.set(read);
  }

  return { ...made.store, refresh: () => ask(true) };
}

/** The page's model folders. */
export const scanFolders: ScanFoldersStore = scanFoldersStore({
  ask(fresh) {
    if (fresh) {
      forget(CONFIG);
    }
    return get(CONFIG);
  },
  every: (intervalMs, task) => every(intervalMs, task, CONFIG),
  unreadable: () => notify("error", unreadable(200)),
});

/** The suggested folders (S-19.20), or `undefined` when there is no answer to use (the reason is shown). */
export async function suggestedFolders(): Promise<string[] | undefined> {
  const value = await get(SUGGESTED);
  if (value === undefined) {
    return undefined;
  }
  const read = readSuggested(value);
  if (read === undefined) {
    notify("error", unreadable(200));
  }
  return read;
}
