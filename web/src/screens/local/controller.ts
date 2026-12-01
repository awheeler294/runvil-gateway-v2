// The Local screen's controller (S-20.9 to S-20.13), apart from drawing: it
// watches the shared list, memory and loads (services/), keeps the screen's
// own choices (the filter, the selected row and a removal's confirmation),
// asks a model's details once per selection and what removing it would
// free once per downloaded selection, and gives the drawing what to show. Closing the
// screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import { makeCleanup } from "../../core/cleanup.ts";
import type { Watchable } from "../../core/store.ts";
import type { Library, LibraryRow } from "../../services/library.ts";
import type { Loads } from "../../services/loads.ts";
import type { Memory } from "../../services/system.ts";
import { type DetailsView, type Does, type Info, type Removal, type Reveal, NO_REMOVAL, detailsView } from "./details.ts";
import { type Filter, type RowView, choose, countText, filtered, rowViews } from "./list.ts";

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly library: Watchable<Library>;
  readonly memory: Watchable<Memory>;
  readonly loads: Watchable<Loads>;
  load(name: string): void;
  unload(name: string): void;
  /** Removes `name`, titled `title`, from disk (S-20.12). */
  remove(name: string, title: string): void;
  /** `GET /admin/model-info?model=<name>`, read; `undefined` when it failed. */
  info(name: string): Promise<Info | undefined>;
  /** What removing `row` would free (S-20.13). */
  frees(row: LibraryRow): Promise<number>;
  /** The body of "Show in Explorer" for `row` (S-20.34), or `null` when not offered. */
  revealBody(row: LibraryRow): string | null;
  /** Sends `POST /admin/reveal` with `body`; whether the file manager opened (a refusal is shown, S-20.6). */
  reveal(body: string): Promise<boolean>;
}

/** Everything the screen shows. */
export interface LocalView {
  /** Whether the list has been read once. */
  readonly known: boolean;
  readonly filter: Filter;
  /** The count of rows shown. */
  readonly count: string;
  readonly rows: readonly RowView[];
  /** The selected model's panel, or `null` when no row is shown. */
  readonly details: DetailsView | null;
}

/** The open screen. */
export interface Local {
  /** Shows the rows of `filter`. */
  filter(filter: Filter): void;
  /** Selects the row of `name`. */
  choose(name: string): void;
  /** Presses a button of the selected model's panel. */
  press(does: Does): void;
  /** Closes the screen: every watch stops. */
  stop(): void;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openLocal(sources: Sources, show: (view: LocalView) => void): Local {
  let open = true;
  let filter: Filter = "all";
  let selected: string | null = null;
  let asked: string | null = null;
  let info: Info | undefined;
  // What removing the selection frees, asked once per downloaded selection.
  let freesAsked: string | null = null;
  let removal: Removal = NO_REMOVAL;
  // "Show in Explorer" for the selection: kept until another is selected.
  let reveal: Reveal & { readonly name: string | null } = { name: null, sending: false, done: false };
  const cleanup = makeCleanup();

  const update = (): void => {
    if (!open) {
      return;
    }
    const library = sources.library.now();
    const rows = filtered(library.rows, filter);
    selected = choose(rows, selected);
    const loads = sources.loads.now();
    if (selected !== asked) {
      ask(selected);
    }
    const row = rows.find((one) => one.name === selected);
    const key = row !== undefined && row.downloaded && row.removable ? `${row.name} ${row.sizeBytes}` : null;
    if (key !== freesAsked) {
      askFrees(key, row);
    }
    if (reveal.name !== selected) {
      reveal = { name: selected, sending: false, done: false };
    }
    const offered = row !== undefined && sources.revealBody(row) !== null;
    show({
      known: library.known,
      filter,
      count: countText(rows.length),
      rows: rowViews(rows, selected, loads),
      details: row === undefined ? null : detailsView(row, info, loads[row.name], sources.memory.now(), removal, offered ? reveal : null),
    });
  };

  // Asks the details of a new selection, once; a late answer for an
  // earlier selection is not used.
  function ask(name: string | null): void {
    asked = name;
    info = undefined;
    if (name === null) {
      return;
    }
    void sources.info(name).then((answer) => {
      if (open && asked === name) {
        info = answer;
        update();
      }
    });
  }

  // Asks what removing `row` frees; a late answer for another is not used.
  function askFrees(key: string | null, row: LibraryRow | undefined): void {
    freesAsked = key;
    removal = NO_REMOVAL;
    if (key === null || row === undefined) {
      return;
    }
    void sources.frees(row).then((frees) => {
      if (open && freesAsked === key) {
        removal = { ...removal, frees };
        update();
      }
    });
  }

  // Sends "Show in Explorer" for `name`, once at a time; the answer counts
  // only while `name` is still selected.
  function showInExplorer(name: string): void {
    const row = sources.library.now().rows.find((one) => one.name === name);
    const body = row === undefined ? null : sources.revealBody(row);
    if (body === null || reveal.sending) {
      return;
    }
    reveal = { name, sending: true, done: false };
    update();
    void sources.reveal(body).then((opened) => {
      if (open && reveal.name === name) {
        reveal = { name, sending: false, done: opened };
        update();
      }
    });
  }

  cleanup.watch(sources.library, update);
  cleanup.watch(sources.memory, update);
  cleanup.watch(sources.loads, update);
  return {
    filter(next) {
      filter = next;
      update();
    },
    choose(name) {
      if (name !== selected) {
        removal = { ...removal, confirming: false };
      }
      selected = name;
      update();
    },
    press(does) {
      if (!open || selected === null) {
        return;
      }
      const name = selected;
      const title = sources.library.now().rows.find((one) => one.name === name)?.title ?? name;
      switch (does) {
        case "load":
          sources.load(name);
          break;
        case "unload":
          sources.unload(name);
          break;
        case "reveal":
          showInExplorer(name);
          break;
        case "confirm-remove":
          if (removal.confirming) {
            sources.remove(name, title);
          }
          removal = { ...removal, confirming: false };
          update();
          break;
        default:
          removal = { ...removal, confirming: does === "remove" };
          update();
      }
    },
    stop() {
      open = false;
      cleanup.run();
    },
  };
}
