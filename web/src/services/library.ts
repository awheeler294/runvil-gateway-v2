// The models on this computer (S-20.9), from `GET /admin/library` (S-9.7):
// one store the screens share. It asks every 5 seconds while a screen
// watches it and the page is showing (S-20.5), tells its watchers only when
// the answer changed, and can be asked afresh after a load or unload
// (S-20.11). A bad or missing field never breaks the list.

import { forget, get, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";

/** The route (S-9.7). */
export const LIBRARY = "/admin/library";

/** How often the list is asked for while showing (S-20.9). */
export const LIST_EVERY_MS = 5_000;

/** One model of the list, as the page uses it. */
export interface LibraryRow {
  /** Its name, for the load routes (a location code for key holders, S-3.11). */
  readonly name: string;
  readonly title: string;
  readonly author: string;
  readonly quant: string;
  /** `org/repo:QUANT`, or `null`. */
  readonly repo: string | null;
  /** Every file it needs is on disk. */
  readonly downloaded: boolean;
  /** Its files' sizes added up (0 when not downloaded or not given). */
  readonly sizeBytes: number;
  /** `unloaded`, `downloading`, `loading`, `ready` or `failed` (S-10.1). */
  readonly state: string;
  /** The last failure's message, or `null`. */
  readonly error: string | null;
  /** Its model server is running and ready. */
  readonly loaded: boolean;
  /** Remove from disk would delete it (S-9.7, S-20.12). */
  readonly removable: boolean;
  /** Its first file, or `null` (paths are `""` for Workshop's panel, S-3.9). */
  readonly file: string | null;
}

/** The list: `known` once a first answer was read. */
export interface Library {
  readonly known: boolean;
  readonly rows: readonly LibraryRow[];
}

/** `value[key]` when `value` is an object. */
function at(value: unknown, key: string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)[key]
    : undefined;
}

/** `value` when it is text, else `fallback`. */
function text<T>(value: unknown, fallback: T): string | T {
  return typeof value === "string" ? value : fallback;
}

/** One row, or `undefined` when it has no name to act on. */
function readRow(value: unknown): LibraryRow | undefined {
  const name = at(value, "name");
  if (typeof name !== "string" || name === "") {
    return undefined;
  }
  const title = text(at(value, "title"), "");
  const size = at(value, "size_bytes");
  const files = at(value, "files");
  const first: unknown = Array.isArray(files) ? files[0] : undefined;
  return {
    name,
    title: title === "" ? name : title,
    author: text(at(value, "author"), ""),
    quant: text(at(value, "quant"), ""),
    repo: text(at(value, "repo"), null),
    downloaded: at(value, "downloaded") === true,
    sizeBytes: typeof size === "number" && Number.isFinite(size) && size > 0 ? size : 0,
    state: text(at(value, "state"), "unloaded"),
    error: text(at(value, "error"), null),
    loaded: at(value, "loaded") === true,
    removable: at(value, "removable") === true,
    file: typeof first === "string" && first !== "" ? first : null,
  };
}

/**
 * The rows of a `GET /admin/library` answer, in its order; `undefined`
 * when it has no `models` list. A row without a name is left out; any
 * other field that is missing or of another kind reads as empty.
 */
export function readLibrary(value: unknown): LibraryRow[] | undefined {
  const models = at(value, "models");
  if (!Array.isArray(models)) {
    return undefined;
  }
  return models.map(readRow).filter((row) => row !== undefined);
}

/** What the store needs: the page's own, or a test's. */
export interface LibraryDeps {
  /** `GET /admin/library` (`fresh`: not an answer kept for identical asks). */
  ask(fresh: boolean): Promise<unknown>;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Shows S-20.6's notice for an answer that is not the list. */
  unreadable(): void;
}

/** The list's store. */
export interface LibraryStore extends Watchable<Library> {
  /** Asks afresh now, and waits for the answer. */
  refresh(): Promise<void>;
}

/** A list store on `deps`. */
export function libraryStore(deps: LibraryDeps): LibraryStore {
  let asked = 0;
  let used = 0;
  // Its timer runs only while a screen watches (OVERNIGHT-DECISIONS.md 3).
  const made = makeStore<Library>({ known: false, rows: [] }, () => deps.every(LIST_EVERY_MS, () => ask(false)));
  async function ask(fresh: boolean): Promise<void> {
    asked += 1;
    const mine = asked;
    const value = await deps.ask(fresh);
    if (value === undefined || mine < used) {
      return;
    }
    const rows = readLibrary(value);
    if (rows === undefined) {
      deps.unreadable();
      return;
    }
    used = mine;
    made.set({ known: true, rows });
  }
  return { ...made.store, refresh: () => ask(true) };
}

/** The page's list. */
export const library: LibraryStore = libraryStore({
  ask(fresh) {
    if (fresh) {
      forget(LIBRARY);
    }
    return get(LIBRARY);
  },
  every: (intervalMs, task) => every(intervalMs, task, LIBRARY),
  unreadable: () => notify("error", unreadable(200)),
});
