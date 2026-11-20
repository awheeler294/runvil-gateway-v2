// The Local screen's controller (S-20.9 to S-20.11), apart from drawing: it
// watches the shared list, memory and loads (services/), keeps the screen's
// own choices (the filter and the selected row), asks a model's details
// once per selection, and gives the drawing what to show. Closing the
// screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import type { Stop, Watchable } from "../../core/store.ts";
import type { Library } from "../../services/library.ts";
import type { Loads } from "../../services/loads.ts";
import type { Memory } from "../../services/system.ts";
import { type DetailsView, type Does, type Info, detailsView } from "./details.ts";
import { type Filter, type RowView, choose, countText, filtered, rowViews } from "./list.ts";

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly library: Watchable<Library>;
  readonly memory: Watchable<Memory>;
  readonly loads: Watchable<Loads>;
  load(name: string): void;
  unload(name: string): void;
  /** `GET /admin/model-info?model=<name>`, read; `undefined` when it failed. */
  info(name: string): Promise<Info | undefined>;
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
  const stops: Stop[] = [];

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
    show({
      known: library.known,
      filter,
      count: countText(rows.length),
      rows: rowViews(rows, selected, loads),
      details: row === undefined ? null : detailsView(row, info, loads[row.name], sources.memory.now()),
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

  stops.push(sources.library.watch(update), sources.memory.watch(update), sources.loads.watch(update));
  return {
    filter(next) {
      filter = next;
      update();
    },
    choose(name) {
      selected = name;
      update();
    },
    press(does) {
      if (!open || selected === null) {
        return;
      }
      if (does === "load") {
        sources.load(selected);
      } else {
        sources.unload(selected);
      }
    },
    stop() {
      open = false;
      for (const stop of stops.splice(0)) {
        stop();
      }
    },
  };
}
