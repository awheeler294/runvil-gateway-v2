// The Discover screen's controller (S-20.15 to S-20.18), apart from drawing:
// the box, the sort, the type chips and "Fits my machine"; the searches
// (only the newest is shown, and a newer one stops the one before); the
// model pages asked six at a time for the filter, stopped at once by a new
// search or by turning the filter off; the selected repo's page,
// versions and model card (asked once); and its downloads. Closing
// the screen stops every watch and wait, and nothing is asked afterwards
// (OVERNIGHT-DECISIONS.md, entry 3).

import type { PathOf } from "../../core/api.ts";
import { makeCleanup } from "../../core/cleanup.ts";
import type { Stop, Watchable } from "../../core/store.ts";
import type { Downloads } from "../../services/downloads.ts";
import { at } from "../../services/fields.ts";
import type { Memory } from "../../services/system.ts";
import { hiddenByFit, smallestVersion } from "./fit.ts";
import { type Result, LIMIT, chipsAfter, compact, downloadedRepos, headText, mergeResults, parseInput, readResult, searchPaths } from "./search.ts";
import { type Version, type VersionRow, readVersions, tableView } from "./versions.ts";

/** A search's answer: Hugging Face's JSON, or the message to show (`null`: already shown, S-20.3, S-20.6). */
export type SearchAnswer = { readonly ok: true; readonly value: unknown } | { readonly ok: false; readonly message: string | null };

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly library: Watchable<{ readonly rows: readonly { readonly repo: string | null; readonly downloaded: boolean }[] }>;
  readonly memory: Watchable<Memory>;
  readonly diskFree: Watchable<number | undefined>;
  readonly downloads: Watchable<Downloads>;
  start(source: string): void;
  cancel(id: number): void;
  /** `GET <path>` of the search route; `signal` stops it. */
  search(path: PathOf<"GET">, signal: AbortSignal): Promise<SearchAnswer>;
  /** `GET /admin/hf/model/{owner}/{name}`, quiet: its JSON, or `undefined`; `signal` stops it. */
  model(owner: string, name: string, signal?: AbortSignal): Promise<unknown>;
  /** `GET .../versions`, quiet: its JSON, or `undefined`. */
  versions(owner: string, name: string): Promise<unknown>;
  /** `GET .../readme`, quiet: the model card's Markdown, or `null` when there is none to show (S-20.16). */
  readme(owner: string, name: string): Promise<string | null>;
  /** Runs `run` after `ms`; gives the stop. */
  later(run: () => void, ms: number): Stop;
}

/** The wait after the last key press (S-20.15). */
export const TYPE_WAIT_MS = 300;

/** The wait after the last chip or sort click, so rapid clicks make one search. */
export const CLICK_WAIT_MS = 150;

/** How many model pages "Fits my machine" asks at a time (S-20.17). */
export const AT_A_TIME = 6;

/** The longest name shown whole in a row. */
export const NAME_MAX = 30;

/** The note when nothing matches (S-20.15). */
export const NO_MATCH = "No GGUF models match that search.";

/** One result row. */
export interface ResultRow {
  readonly id: string;
  readonly owner: string;
  readonly name: string;
  /** The name, cut at 30 characters with "…". */
  readonly text: string;
  readonly downloaded: boolean;
  readonly likes: string | null;
  readonly downloads: string | null;
  readonly updated: string | null;
  readonly selected: boolean;
}

/** The versions part of the panel. */
export type VersionsView =
  | { readonly kind: "loading" | "none" | "failed" }
  | { readonly kind: "table"; readonly rows: readonly VersionRow[]; readonly hidden: number };

/** The selected repo's panel. */
export interface DetailsView {
  readonly id: string;
  readonly owner: string;
  readonly name: string;
  readonly downloaded: boolean;
  readonly downloads: string | null;
  readonly likes: string | null;
  readonly updated: string | null;
  /** Up to 14 of its tags. */
  readonly tags: readonly string[];
  readonly versions: VersionsView;
  /** The model card's Markdown, once it came; `null` while it is asked, or when there is none to show. */
  readonly card: string | null;
}

/** Everything the screen shows. */
export interface DiscoverView {
  readonly sort: string;
  readonly chips: readonly string[];
  readonly fitsOnly: boolean;
  readonly head: string;
  readonly list: { readonly kind: "rows"; readonly rows: readonly ResultRow[] } | { readonly kind: "note"; readonly text: string };
  readonly details: DetailsView | null;
}

/** The open screen. */
export interface Discover {
  type(text: string): void;
  sort(value: string): void;
  chip(label: string): void;
  fits(): void;
  choose(id: string): void;
  download(source: string): void;
  cancel(id: number): void;
  stop(): void;
}

type Versions = { readonly kind: "loading" | "failed" } | { readonly kind: "ok"; readonly versions: readonly Version[] };

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openDiscover(sources: Sources, show: (view: DiscoverView) => void): Discover {
  let open = true;
  let box = "";
  let sort = "downloads";
  let chips: string[] = [];
  let fitsOnly = false;
  let round = 0;
  let searching = true;
  let results: Result[] = [];
  let capped = false;
  let note: string | null = null;
  let selected: string | null = null;
  let waiting: Stop | undefined;
  let searchRun: AbortController | undefined;
  let probeRun: AbortController | undefined;
  const pages = new Map<string, Promise<unknown>>();
  const pageValues = new Map<string, unknown>();
  const smallest = new Map<string, number | null>();
  const versions = new Map<string, Versions>();
  const cards = new Map<string, string | null>();
  let running = new Set<string>();
  const cleanup = makeCleanup();
  const key = (id: string): string => id.toLowerCase();

  function page(result: Result): Promise<unknown> {
    const known = pages.get(key(result.id));
    if (known !== undefined) {
      return known;
    }
    const asked = sources.model(result.owner, result.name).then((value) => {
      if (value === undefined) {
        pages.delete(key(result.id));
      } else {
        pageValues.set(key(result.id), value);
      }
      return value;
    });
    pages.set(key(result.id), asked);
    return asked;
  }

  function askVersions(result: Result): void {
    const id = key(result.id);
    if (versions.get(id)?.kind !== "ok") {
      versions.set(id, { kind: "loading" });
    }
    void sources.versions(result.owner, result.name).then((value) => {
      const read = readVersions(value);
      const before = versions.get(id);
      if (read !== undefined) {
        versions.set(id, { kind: "ok", versions: read });
      } else if (before?.kind !== "ok") {
        versions.set(id, { kind: "failed" });
      }
      update();
    });
  }

  /** Asks the model card of `result` once while the screen is open (S-20.16). */
  function askCard(result: Result): void {
    const id = key(result.id);
    if (cards.has(id)) {
      return;
    }
    cards.set(id, null);
    void sources.readme(result.owner, result.name).then((text) => {
      cards.set(id, text);
      update();
    });
  }

  const shownResults = (): Result[] =>
    fitsOnly ? results.filter((one) => !hiddenByFit(one.name, smallest.get(key(one.id)), sources.memory.now())) : results;

  function update(): void {
    if (!open) {
      return;
    }
    const shown = shownResults();
    if (selected === null || !shown.some((one) => one.id === selected)) {
      selected = shown[0]?.id ?? null;
    }
    const chosen = shown.find((one) => one.id === selected);
    if (chosen !== undefined && !versions.has(key(chosen.id))) {
      askVersions(chosen);
      void page(chosen).then(update);
    }
    if (chosen !== undefined) {
      askCard(chosen);
    }
    const mine = downloadedRepos(sources.library.now().rows);
    const checking = results.some((one) => !smallest.has(key(one.id)));
    show({
      sort,
      chips,
      fitsOnly,
      head: headText({ searching, count: results.length, capped, fit: fitsOnly && !searching ? { shown: shown.length, checking } : null }),
      list:
        searching || (note === null && results.length > 0)
          ? { kind: "rows", rows: searching ? [] : shown.map((one) => row(one, mine)) }
          : { kind: "note", text: note ?? NO_MATCH },
      details: searching || chosen === undefined ? null : details(chosen, mine),
    });
  }

  function row(result: Result, mine: Set<string>): ResultRow {
    const characters = Array.from(result.name);
    return {
      id: result.id,
      owner: result.owner,
      name: result.name,
      text: characters.length > NAME_MAX ? `${characters.slice(0, NAME_MAX).join("")}…` : result.name,
      downloaded: mine.has(key(result.id)),
      likes: result.likes === null ? null : String(result.likes),
      downloads: compact(result.downloads),
      updated: result.updated,
      selected: result.id === selected,
    };
  }

  function details(result: Result, mine: Set<string>): DetailsView {
    const value = pageValues.get(key(result.id));
    const fresh = value === undefined ? undefined : readResult(value);
    const tags = at(value, "tags");
    const state = versions.get(key(result.id)) ?? { kind: "loading" };
    const downloads = sources.downloads.now();
    let shown: VersionsView;
    if (state.kind === "ok") {
      shown =
        state.versions.length === 0
          ? { kind: "none" }
          : {
              kind: "table",
              ...tableView(result.id, state.versions, {
                memory: sources.memory.now(),
                fitsOnly,
                jobs: downloads.rows,
                starting: downloads.starting,
                cancelling: downloads.cancelling,
                diskFree: sources.diskFree.now(),
              }),
            };
    } else {
      shown = state;
    }
    return {
      id: result.id,
      owner: result.owner,
      name: result.name,
      downloaded: mine.has(key(result.id)),
      downloads: compact(fresh?.downloads ?? result.downloads),
      likes: (fresh?.likes ?? result.likes)?.toString() ?? null,
      updated: fresh?.updated ?? result.updated,
      tags: Array.isArray(tags) ? tags.filter((tag): tag is string => typeof tag === "string").slice(0, 14) : [],
      versions: shown,
      card: cards.get(key(result.id)) ?? null,
    };
  }

  async function run(): Promise<void> {
    round += 1;
    const mine = round;
    stopProbe();
    searchRun?.abort();
    const signal = new AbortController();
    searchRun = signal;
    searching = true;
    update();
    const input = parseInput(box);
    let found: Result[] = [];
    let failed: string | null = null;
    let full = false;
    if (input.kind === "repo") {
      const result: Result = { id: `${input.owner}/${input.name}`, owner: input.owner, name: input.name, likes: null, downloads: null, updated: null };
      const value = await page(result);
      const read = readResult(value);
      found = read === undefined ? [] : [read];
    } else {
      const answers = await Promise.all(searchPaths(input.q, sort, chips).map((path) => sources.search(path, signal.signal)));
      const bad = answers.find((answer) => !answer.ok);
      if (bad !== undefined && !bad.ok) {
        failed = bad.message ?? "";
      } else {
        const values = answers.map((answer) => (answer.ok ? answer.value : undefined));
        found = mergeResults(values);
        full = values.some((value) => Array.isArray(value) && value.length >= LIMIT);
      }
    }
    if (!open || mine !== round) {
      return;
    }
    searching = false;
    results = found;
    capped = full;
    note = failed;
    probe();
    update();
  }

  /** Stops the size checks at once: those asked are stopped, the rest dropped. */
  function stopProbe(): void {
    probeRun?.abort();
    probeRun = undefined;
  }

  /** With "Fits my machine", asks the model pages of the results not yet known, six at a time. */
  function probe(): void {
    stopProbe();
    if (!fitsOnly || !open) {
      return;
    }
    const run = new AbortController();
    probeRun = run;
    const queue = results.filter((one) => !smallest.has(key(one.id)));
    const worker = async (): Promise<void> => {
      for (let next = queue.shift(); next !== undefined && !run.signal.aborted; next = queue.shift()) {
        const known = pageValues.get(key(next.id));
        const value = known ?? (await sources.model(next.owner, next.name, run.signal));
        if (run.signal.aborted) {
          return;
        }
        if (value !== undefined) {
          pageValues.set(key(next.id), value);
        }
        smallest.set(key(next.id), smallestVersion(value));
        update();
      }
    };
    for (let at = 0; at < AT_A_TIME; at += 1) {
      void worker();
    }
  }

  /** Asks again the versions of a repo whose download stopped running (S-20.18). */
  function downloadsChanged(now: Downloads): void {
    const next = new Set(now.rows.filter((one) => one.status === "running").map((one) => key(one.source)));
    for (const source of running) {
      if (!next.has(source)) {
        const repo = source.slice(0, source.lastIndexOf(":"));
        const result = results.find((one) => key(one.id) === repo);
        if (result !== undefined && versions.has(repo)) {
          askVersions(result);
        }
      }
    }
    running = next;
    update();
  }

  const search = (): void => {
    waiting?.();
    waiting = undefined;
    void run();
  };

  /** Searches `ms` after the last call. */
  const searchSoon = (ms: number): void => {
    waiting?.();
    waiting = sources.later(search, ms);
  };

  cleanup.watch(sources.library, update);
  cleanup.watch(sources.memory, update);
  cleanup.watch(sources.diskFree, update);
  cleanup.watch(sources.downloads, downloadsChanged);
  search();
  return {
    type(text) {
      if (!open) {
        return;
      }
      box = text;
      searchSoon(TYPE_WAIT_MS);
    },
    sort(value) {
      sort = value;
      if (open) {
        searchSoon(CLICK_WAIT_MS);
        update();
      }
    },
    chip(label) {
      chips = chipsAfter(chips, label);
      if (open) {
        searchSoon(CLICK_WAIT_MS);
        update();
      }
    },
    fits() {
      fitsOnly = !fitsOnly;
      probe();
      update();
    },
    choose(id) {
      selected = id;
      update();
    },
    download(source) {
      if (open) {
        sources.start(source);
      }
    },
    cancel(id) {
      if (open) {
        sources.cancel(id);
      }
    },
    stop() {
      open = false;
      waiting?.();
      waiting = undefined;
      stopProbe();
      searchRun?.abort();
      cleanup.run();
    },
  };
}
