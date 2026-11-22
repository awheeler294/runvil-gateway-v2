// The Caches card's controller (S-20.33), apart from drawing it: it asks
// `GET /admin/caches` when opened and, on Refresh, with `refresh=1`
// (S-19.36); a Hugging Face row's contents (`GET /admin/caches/{key}`,
// S-19.37) when first opened; and, after asking first, sends the ticked
// caches to `POST /admin/caches/clear` (S-19.38) and says what was freed and
// any errors. Only rows the Gateway says can be cleared, and does not block,
// have a tick box; none is ticked for you. One call at a time; an answer
// that comes after the card closed, or after Refresh or Clear replaced what
// it was for, is not used.

import { type CacheRow, type Caches, type Entries, readCaches, readCleared, readEntries } from "./caches-read.ts";
import {
  CLEAR_UNKNOWN,
  CONTENTS_EMPTY,
  CONTENTS_FAILED,
  CONTENTS_LOADING,
  CONTENTS_TRUNCATED,
  FAILED,
  HF_KEYS,
  LOADING,
  MODELS_KEY,
  MODELS_NOTE,
  MODELS_WARNING,
  NO_ROWS,
  QUESTION,
  REFRESHING,
  cacheName,
  entriesText,
  freeText,
  freedText,
  questionLine,
  sizeText,
} from "./caches-words.ts";

/**
 * What `POST /admin/caches/clear` gave: its JSON; `refused` (the Gateway
 * answered with a refusal, shown as a notice: nothing was cleared); or
 * `unknown` (no answer: a time limit, the network or the bridge gave up, so
 * the clear may still be running).
 */
export type ClearReply = { readonly ok: true; readonly value: unknown } | "refused" | "unknown";

/** The routes the card uses: the page's own, or a test's. */
export interface CachesDeps {
  /** `GET /admin/caches`, with `refresh=1` when `refresh`; `undefined` when it failed (the reason was shown). */
  list(refresh: boolean): Promise<unknown>;
  /** `GET /admin/caches/{key}`. */
  entries(key: string): Promise<unknown>;
  /** `POST /admin/caches/clear` with `body`. */
  clear(body: string): Promise<ClearReply>;
}

/** What the owner can do. */
export type Press =
  | { readonly does: "refresh" | "clear" | "yes" | "no" }
  | { readonly does: "tick"; readonly key: string; readonly on: boolean }
  | { readonly does: "contents"; readonly key: string };

/** A Hugging Face row's contents, while open. */
export interface ContentsView {
  readonly items: readonly { readonly name: string; readonly path: string; readonly size: string }[];
  /** What is said under them: on its way, failed, empty or cut short. */
  readonly lines: readonly string[];
}

/** One row of the card. */
export interface RowView {
  readonly key: string;
  readonly name: string;
  readonly size: string;
  /** Its measured folders. */
  readonly paths: readonly string[];
  readonly count: string;
  /** Whether it has a tick box. */
  readonly tickable: boolean;
  /**
   * While sizes are still measured (`refreshing`), why its tick box waits:
   * nothing is cleared until its size is known. Else `null`.
   */
  readonly measuring: string | null;
  readonly ticked: boolean;
  /** The models folder's warning, when it can be ticked. */
  readonly warning: string | null;
  /** Why it is not cleared (`blocked_reason`). */
  readonly reason: string | null;
  /** "Contents" or "Hide" on a Hugging Face row, else `null`. */
  readonly contentsButton: string | null;
  readonly contents: ContentsView | null;
}

/** Everything the card shows. */
export interface CachesView {
  /** Whether sizes were read. */
  readonly known: boolean;
  /** A call is on its way: Refresh, the ticks and Clear wait. */
  readonly busy: boolean;
  readonly refreshButton: string;
  /** The free space, or `null`. */
  readonly free: string | null;
  /** Said instead of rows: measuring, failed, none. */
  readonly status: string | null;
  readonly refreshing: string | null;
  readonly rows: readonly RowView[];
  readonly total: string | null;
  readonly canClear: boolean;
  readonly question: { readonly text: string; readonly items: readonly string[]; readonly note: string | null } | null;
  readonly outcome: { readonly kind: "ok" | "warn"; readonly lines: readonly string[] } | null;
}

/** The open card. */
export interface CachesCard {
  press(press: Press): void;
  /** Closes it: later answers are not used. */
  stop(): void;
}

/** The sketch's order: the Gateway's own rows, then the Hugging Face rows, then the rest, each in the Gateway's order. */
const GROUPS = ["gateway", "models"];

function rank(row: CacheRow): number {
  const at = GROUPS.indexOf(row.group);
  return at === -1 ? GROUPS.length : at;
}

/** Whether the row gets a tick box: the Gateway can clear it and does not block it. */
function tickable(row: CacheRow): boolean {
  return row.clearable && row.blocked === null;
}

/** Opens the card on `deps`; `show` is told what to show at each change. */
export function openCaches(deps: CachesDeps, show: (view: CachesView) => void): CachesCard {
  let open = true;
  let caches: Caches | undefined;
  let loading = false;
  let clearing = false;
  let asking = false;
  let outcome: CachesView["outcome"] = null;
  const ticked = new Set<string>();
  const opened = new Set<string>();
  const contents = new Map<string, Entries | "loading" | "failed">();
  // Refresh and Clear start a new round; an answer from an earlier one is not used.
  let round = 0;

  /** The rows shown: those with a folder, in the sketch's order. */
  const rows = (): CacheRow[] => (caches?.rows ?? []).filter((row) => row.present).sort((a, b) => rank(a) - rank(b));
  // The answer says only that some row is still measured, not which: until
  // every size is known, no row can be ticked (the conductor's rule).
  const measuring = (): boolean => caches?.refreshing === true;
  const canTick = (row: CacheRow): boolean => tickable(row) && !measuring();
  const chosen = (): CacheRow[] => rows().filter((row) => canTick(row) && ticked.has(row.key));
  const busy = (): boolean => loading || clearing;

  function render(): void {
    if (open) {
      show(view());
    }
  }

  function status(): string | null {
    if (caches === undefined) {
      return loading ? LOADING : FAILED;
    }
    return rows().length === 0 ? NO_ROWS : null;
  }

  function contentsView(key: string): ContentsView | null {
    const now = contents.get(key);
    if (!opened.has(key) || now === undefined) {
      return null;
    }
    if (now === "loading" || now === "failed") {
      return { items: [], lines: [now === "loading" ? CONTENTS_LOADING : CONTENTS_FAILED] };
    }
    const lines = [...(now.entries.length === 0 ? [CONTENTS_EMPTY] : []), ...(now.truncated ? [CONTENTS_TRUNCATED] : [])];
    return { items: now.entries.map((entry) => ({ name: entry.name, path: entry.path, size: sizeText(entry.size) })), lines };
  }

  function rowView(row: CacheRow): RowView {
    const boxed = tickable(row);
    const hf = HF_KEYS.includes(row.key);
    return {
      key: row.key,
      name: cacheName(row.key),
      size: sizeText(row.size),
      paths: row.measuredPaths.length > 0 ? row.measuredPaths : row.paths,
      count: entriesText(row.entries),
      tickable: boxed,
      measuring: boxed && measuring() ? REFRESHING : null,
      ticked: canTick(row) && ticked.has(row.key),
      warning: boxed && row.key === MODELS_KEY ? MODELS_WARNING : null,
      reason: row.blocked,
      contentsButton: hf ? (opened.has(row.key) ? "Hide" : "Contents") : null,
      contents: hf ? contentsView(row.key) : null,
    };
  }

  function view(): CachesView {
    const going = chosen();
    return {
      known: caches !== undefined,
      busy: busy(),
      refreshButton: loading ? "Measuring…" : "Refresh",
      free: caches?.free === null || caches === undefined ? null : freeText(caches.free),
      status: status(),
      refreshing: caches?.refreshing === true ? REFRESHING : null,
      rows: rows().map(rowView),
      total: caches?.total === null || caches === undefined ? null : sizeText(caches.total),
      canClear: going.length > 0 && !busy(),
      question: asking
        ? {
            text: QUESTION,
            items: going.map((row) => questionLine(row.key, row.clearSize)),
            note: going.some((row) => row.key === MODELS_KEY) ? MODELS_NOTE : null,
          }
        : null,
      outcome,
    };
  }

  /** Uses new sizes: ticks on rows no longer clearable, or still measured, go. */
  function use(now: Caches): void {
    caches = now;
    if (measuring()) {
      asking = false;
    }
    const shown = new Set(rows().filter(canTick).map((row) => row.key));
    for (const key of [...ticked]) {
      if (!shown.has(key)) {
        ticked.delete(key);
      }
    }
  }

  /** A new round: contents read before are asked again when next opened. */
  function newRound(): void {
    round += 1;
    opened.clear();
    contents.clear();
  }

  async function ask(refresh: boolean): Promise<void> {
    loading = true;
    render();
    const now = readCaches(await deps.list(refresh));
    loading = false;
    if (!open) {
      return;
    }
    if (now !== undefined) {
      use(now);
    }
    render();
  }

  async function askContents(key: string): Promise<void> {
    const mine = round;
    contents.set(key, "loading");
    render();
    const now = readEntries(await deps.entries(key));
    if (!open || mine !== round) {
      return;
    }
    contents.set(key, now ?? "failed");
    render();
  }

  async function clear(): Promise<void> {
    const keys = chosen().map((row) => row.key);
    clearing = true;
    asking = false;
    outcome = null;
    render();
    const reply = await deps.clear(JSON.stringify({ keys }));
    clearing = false;
    if (!open) {
      return;
    }
    const answer = typeof reply === "string" ? undefined : readCleared(reply.value);
    ticked.clear();
    newRound();
    if (answer === undefined) {
      // A refusal was shown as a notice; with no answer at all, what
      // happened is not known. Either way the sizes are asked again.
      outcome = reply === "refused" ? null : { kind: "warn", lines: [CLEAR_UNKNOWN] };
      void ask(false);
      return;
    }
    const errors = answer.results.flatMap((result) => result.errors.map((error) => `${cacheName(result.key)}: ${error}`));
    outcome = { kind: errors.length === 0 ? "ok" : "warn", lines: [freedText(answer.freed, answer.results.length, errors.length), ...errors] };
    if (answer.sizes === undefined) {
      void ask(false);
      return;
    }
    use(answer.sizes);
    render();
  }

  function toggleContents(key: string): void {
    if (!HF_KEYS.includes(key) || !rows().some((row) => row.key === key)) {
      return;
    }
    if (opened.has(key)) {
      opened.delete(key);
      render();
      return;
    }
    opened.add(key);
    const now = contents.get(key);
    if (now === undefined || now === "failed") {
      void askContents(key);
      return;
    }
    render();
  }

  void ask(false);

  return {
    press(press) {
      if (!open) {
        return;
      }
      switch (press.does) {
        case "refresh":
          if (!busy()) {
            outcome = null;
            asking = false;
            newRound();
            void ask(true);
          }
          break;
        case "tick":
          if (!busy() && rows().some((row) => row.key === press.key && canTick(row))) {
            if (press.on) {
              ticked.add(press.key);
            } else {
              ticked.delete(press.key);
            }
            asking = false;
            render();
          }
          break;
        case "contents":
          toggleContents(press.key);
          break;
        case "clear":
          if (chosen().length > 0 && !busy()) {
            asking = true;
            render();
          }
          break;
        case "yes":
          if (asking && !busy() && chosen().length > 0) {
            void clear();
          }
          break;
        default:
          asking = false;
          render();
      }
    },
    stop() {
      open = false;
    },
  };
}
